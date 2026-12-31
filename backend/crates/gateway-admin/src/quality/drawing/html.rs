//! 解析完整页面，按白名单重建布局。从不将 HTML5 解析器修复的残缺页面直接交给浏览器。
use super::{MAX_BYTES, MAX_DEPTH, MAX_NODES, SVG, css, escape, local_ids, svg};
use regex::Regex;
use scraper::{ElementRef, Html, Node};
use std::sync::LazyLock;

const HTML: &str = "http://www.w3.org/1999/xhtml";
// 下载后不再有管理端的 iframe 沙箱，页面自身也必须在首个样式之前禁止外部访问。
const POLICY: &str = r#"<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">"#;

pub(super) fn page(answer: &str) -> Option<String> {
    // 模型可能附带代码围栏。只允许文档外的纯文本，要求显式闭合 html 和 body。
    static OPEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i-u)^(?:<!doctype\s+html\s*>\s*)?<html(?:\s|>)").unwrap());
    static BODY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)<body(?:\s|>)").unwrap());
    static END: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i-u)</body\s*>\s*</html\s*>").unwrap());
    let source = &answer[answer.find('<')?..];
    let end = END.find(source)?.end();
    let (source, after) = source.split_at(end);
    if after.contains('<')
        || !OPEN.is_match(source)
        || !BODY.is_match(source)
        || source.matches('<').count() > MAX_NODES as usize * 2
    {
        return None;
    }
    // 缺少 doctype 不影响页面内容，为它统一补上标准模式声明。其他解析错误均拒绝。
    let doc = if source.starts_with("<!") {
        Html::parse_document(source)
    } else {
        Html::parse_document(&format!("<!doctype html>{source}"))
    };
    if !doc.errors.is_empty() || doc.tree.nodes().count() > MAX_NODES as usize {
        return None;
    }
    let mut page = Page {
        out: String::from("<!doctype html>"),
        ..Default::default()
    };
    page.element(doc.root_element(), 0)?;
    // CSS 绘图可以完全不使用 SVG，但必须同时有布局和样式。这里不判断画的内容。
    (page.out.len() <= MAX_BYTES && (page.svg || (page.layout && page.styled))).then_some(page.out)
}

#[derive(Default)]
struct Page {
    out: String,
    svg: bool,
    layout: bool,
    styled: bool,
}

impl Page {
    fn element(&mut self, node: ElementRef<'_>, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH || self.out.len() > MAX_BYTES {
            return None;
        }
        let el = node.value();
        let tag = el.name();
        if tag == "svg" && el.name.ns.as_str() == SVG {
            // HTML5 对内联 SVG 有单独的命名空间规则。拒绝其中的 HTML 集成点，
            // 只采用独立 SVG 校验器的输出，并将页面深度计入同一个上限。
            if node
                .descendent_elements()
                .any(|e| e.value().name.ns.as_str() != SVG)
            {
                return None;
            }
            let mut xml = node.html().replace("&nbsp;", "&#160;");
            if xml.contains("xlink:href=") && !xml.contains("xmlns:xlink=") {
                xml.insert_str(4, r#" xmlns:xlink="http://www.w3.org/1999/xlink""#);
            }
            self.out.push_str(&svg(&xml, depth)?);
            self.svg = true;
            return Some(());
        }
        if el.name.ns.as_str() != HTML {
            return None;
        }
        match tag {
            "html" | "head" | "body" | "title" | "style" => {}
            "meta" => return self.metadata(node),
            "main" | "section" | "article" | "aside" | "header" | "footer" | "figure"
            | "figcaption" | "div" | "span" | "p" | "b" | "i" | "u" | "em" | "strong" | "small"
            | "sub" | "sup" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ol" | "ul" | "li"
            | "pre" | "code" | "hr" | "br" => self.layout = true,
            _ => return None,
        }
        self.out.push('<');
        self.out.push_str(tag);
        for (name, value) in el.attrs() {
            self.out.push(' ');
            self.out.push_str(name);
            self.out.push_str("=\"");
            match name {
                "lang" | "dir" | "class" | "id" | "title" | "role" | "aria-label"
                | "aria-hidden" => {
                    escape(value, &mut self.out);
                }
                "aria-labelledby" | "aria-describedby" if local_ids(value) => {
                    escape(value, &mut self.out);
                }
                "type" if tag == "style" && value.eq_ignore_ascii_case("text/css") => {
                    self.out.push_str("text/css");
                }
                "style" => {
                    let style = css(value)?;
                    self.styled |= !style.trim().is_empty();
                    self.layout |= tag == "body" && !style.trim().is_empty();
                    escape(&style, &mut self.out);
                }
                _ => return None,
            }
            self.out.push('"');
        }
        self.out.push('>');
        match tag {
            "br" | "hr" => return Some(()),
            "head" => self.out.push_str(POLICY),
            _ => {}
        }
        for child in node.children() {
            match child.value() {
                Node::Comment(_) => {}
                Node::Text(text) if tag == "style" => {
                    // style 是 HTML 原始文本元素，实体不会被解码。css 已拒绝任何 '<'。
                    let style = css(text)?;
                    self.styled |= !style.trim().is_empty();
                    self.out.push_str(&style);
                }
                Node::Text(text) => {
                    self.layout |= tag == "body" && !text.trim().is_empty();
                    escape(text, &mut self.out);
                }
                Node::Element(_) => self.element(ElementRef::wrap(child)?, depth + 1)?,
                _ => return None,
            }
        }
        self.out.push_str("</");
        self.out.push_str(tag);
        self.out.push('>');
        Some(())
    }

    // 不接受模型指定的 http-equiv、跳转或编码覆盖。编码由固定页头提供。
    fn metadata(&mut self, node: ElementRef<'_>) -> Option<()> {
        let count = node.value().attrs().count();
        if count == 1 && node.attr("charset")?.eq_ignore_ascii_case("utf-8") {
            return Some(());
        }
        if count != 2 || !node.attr("name")?.eq_ignore_ascii_case("viewport") {
            return None;
        }
        self.out.push_str("<meta name=\"viewport\" content=\"");
        escape(node.attr("content")?, &mut self.out);
        self.out.push_str("\">");
        Some(())
    }
}
