//! 模型回答始终是不可信文本。仅展示和下载重建后的 HTML 页面或独立 SVG。
mod html;
use super::{Artwork, DrawingFormat, Item, Task};
use regex::Regex;
use roxmltree::{Document, Node, ParsingOptions};
use std::{borrow::Cow, sync::LazyLock};

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const MAX_BYTES: usize = 512 * 1024;
const MAX_NODES: u32 = 16_384;
const MAX_DEPTH: usize = 64;

pub(super) fn instructions(format: DrawingFormat) -> (&'static str, String) {
    let (rule, output) = match format {
        DrawingFormat::Html => (
            "html",
            "只输出一份完整的 HTML 页面，保留页面布局和内联图形，不得只返回其中的 SVG。",
        ),
        DrawingFormat::Svg => ("svg", "只输出一份完整、独立的 SVG 文档。"),
        DrawingFormat::Auto => (
            "auto",
            "按题目指定的格式输出一份完整的 HTML 页面或独立 SVG 文档。",
        ),
    };
    let html = if rule == "svg" {
        ""
    } else {
        "HTML 必须显式包含并闭合 html、head、body，使用页内 CSS 和普通布局元素或内联 SVG 绘图。"
    };
    (
        rule,
        format!(
            "{output}{html}SVG 使用 SVG 命名空间与 viewBox。动画仅使用 CSS 或 SMIL，引用仅限文档内。禁止脚本、事件、链接、外部资源、嵌入图片、表单、嵌套网页或调用工具。"
        ),
    )
}

pub(super) fn finish(item: &mut Item, rule: &str) {
    if item.status != "completed" || item.finish.as_deref() != Some("Stop") {
        return;
    }
    match validate(&item.answer, rule) {
        Ok(art) => {
            item.artwork = Some(art.content);
            item.artwork_format = Some(art.format.into());
        }
        Err(status) => item.status = status.into(),
    }
}

/// 仅为已结束的单账号详情补充预览。整批中其他账号的进度不影响该作品，
/// 原始回答、当时的作品字段、题目状态和判定均保持不变。
pub(super) fn revalidate(task: &mut Task) {
    let (Some(id), [question], [item]) = (
        task.run_id.as_deref(),
        task.plan.questions.as_slice(),
        task.items.as_mut_slice(),
    ) else {
        return;
    };
    let format = match item.status.as_str() {
        "invalid_html" => "html",
        "invalid_svg" => "svg",
        _ => return,
    };
    if task.plan.selection.module != "drawing"
        || question.module != "drawing"
        || item.index != 0
        || item.finish.as_deref() != Some("Stop")
        || item.error.is_some()
        || !task.runs.iter().any(|run| {
            run.id == id
                && run.module == "drawing"
                && run.status == "completed"
                && run.verdict == "unknown"
                && run.total == 1
                && run.completed == 1
                && run.error.is_none()
        })
    {
        return;
    }
    item.revalidated_artwork = validate(&item.answer, &question.rule)
        .ok()
        .filter(|art| art.format == format);
}

fn validate(answer: &str, rule: &str) -> Result<Artwork, &'static str> {
    // 先按首个文档标签分流。HTML 校验失败后不能回退到抽取页面中的某个 SVG。
    let input = answer.split_once('<').map(|(_, tag)| tag).unwrap_or("");
    let starts = |tag: &str| {
        input
            .get(..tag.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(tag))
    };
    let html = starts("html") || starts("!doctype");
    if !html && !starts("svg") && !starts("?xml") {
        return Err("invalid_artwork");
    }
    let invalid = if html { "invalid_html" } else { "invalid_svg" };
    if answer.len() > MAX_BYTES || answer.contains('\0') {
        return Err(invalid);
    }
    let (format, content) = if html {
        ("html", html::page(answer))
    } else {
        ("svg", artwork(answer))
    };
    let content = content.ok_or(invalid)?;
    // 题型在预览时已冻结。题目要求整页时，单独返回一段 SVG 也不算完成。
    if rule != "auto" && rule != format {
        return Err("wrong_format");
    }
    Ok(Artwork { format, content })
}

fn artwork(answer: &str) -> Option<String> {
    // 允许说明文字、代码围栏及 XML 声明，拒绝包裹在其他标签中或多份拼接的文档。
    let start = answer.find("<svg")?;
    let end = answer.rfind("</svg>")? + "</svg>".len();
    let prefix = answer[..start].trim_end();
    if prefix.contains('<')
        && !(prefix.ends_with("?>")
            && prefix.split_once('<')?.1.starts_with("?xml ")
            && prefix.matches('<').count() == 1)
    {
        return None;
    }
    if answer[end..].contains('<') {
        return None;
    }
    svg(answer.get(start..end)?, 0)
}

fn svg(input: &str, depth: usize) -> Option<String> {
    let doc = Document::parse_with_options(
        input,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_NODES,
            entity_resolver: None,
        },
    )
    .ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }
    let mut out = String::with_capacity(input.len());
    if !write_node(root, depth, &mut out)? || out.len() > MAX_BYTES {
        return None;
    }
    Some(out)
}

fn escape(value: &str, out: &mut String) {
    for ch in value.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn fragment(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(local_id)
}

fn local_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}

// 标题和说明只接受静态的文档内 ID 列表，不能作为 SMIL 动画的目标。
fn local_ids(value: &str) -> bool {
    let mut ids = value.split_ascii_whitespace();
    ids.next().is_some_and(local_id) && ids.all(local_id)
}

// 用空格替代注释，校验并输出同一个字符串，避免注释拼接出另一条指令或函数名。
fn css(value: &str) -> Option<Cow<'_, str>> {
    static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
    let value = COMMENT.replace_all(value, " ");
    safe_style(&value).then_some(value)
}

// 版式、颜色、动画及条件查询不依赖函数清单。单独拦截会取资源或执行代码的语法。
// 先消耗完整的文档内引用，再检查剩余的 URL。CSS 只认 ASCII 空白，不能把相对路径
// 前的不换行空格当作分隔符。CSS 转义可隐藏关键字，未经解析不能直接放行。
fn safe_style(value: &str) -> bool {
    static LOCAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r##"(?i-u)url\([ \t\r\n\f]*(?:#[a-z0-9_.:-]+|'#[a-z0-9_.:-]+'|"#[a-z0-9_.:-]+")[ \t\r\n\f]*\)"##,
        )
        .unwrap()
    });
    static ACTIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)@\s*(?:import|font-face|namespace|charset|(?:-moz-)?document|color-profile)\b",
            r"|(?:url|src|image|image-set|cross-fade|paint|expression|url-prefix)\s*\(",
            r"|attr\s*\([^)]*\burl\b",
            r"|(?:-moz-binding|behavior)\s*:",
            r"|</style|<!--",
        ))
        .unwrap()
    });
    !value.contains(['\\', '\0'])
        && !value.contains("/*")
        && !value.contains("*/")
        && !ACTIVE.is_match(&LOCAL.replace_all(value, "none"))
}

// HTML 和 SVG 只保留静态展示内容。下载后的文件可能脱离沙箱单独打开，
// 不能只依靠管理端 iframe 或页面 CSP 阻止脚本、外部资源和嵌入文档。
fn passive_tag(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "script"
            | "noscript"
            | "template"
            | "plaintext"
            | "xmp"
            | "handler"
            | "listener"
            | "iframe"
            | "frame"
            | "frameset"
            | "noframes"
            | "fencedframe"
            | "portal"
            | "object"
            | "embed"
            | "noembed"
            | "applet"
            | "foreignobject"
            | "base"
            | "link"
            | "a"
            | "area"
            | "map"
            | "img"
            | "image"
            | "feimage"
            | "picture"
            | "audio"
            | "video"
            | "source"
            | "track"
            | "font-face-uri"
            | "form"
            | "button"
            | "input"
            | "select"
            | "textarea"
            | "discard"
    )
}

fn passive_attr(name: &str, value: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if name.starts_with("on") || name.contains(':') {
        return false;
    }
    // ARIA 的引用型属性须指向文档内 ID，状态和文本属性只作静态展示。
    if let Some(aria) = name.strip_prefix("aria-") {
        return match aria {
            "labelledby" | "describedby" | "controls" | "owns" | "flowto" | "details"
            | "errormessage" | "activedescendant" => local_ids(value),
            "atomic"
            | "autocomplete"
            | "braillelabel"
            | "brailleroledescription"
            | "busy"
            | "checked"
            | "colcount"
            | "colindex"
            | "colindextext"
            | "colspan"
            | "current"
            | "description"
            | "disabled"
            | "dropeffect"
            | "expanded"
            | "grabbed"
            | "haspopup"
            | "hidden"
            | "invalid"
            | "keyshortcuts"
            | "label"
            | "level"
            | "live"
            | "modal"
            | "multiline"
            | "multiselectable"
            | "orientation"
            | "placeholder"
            | "posinset"
            | "pressed"
            | "readonly"
            | "relevant"
            | "required"
            | "roledescription"
            | "rowcount"
            | "rowindex"
            | "rowindextext"
            | "rowspan"
            | "selected"
            | "setsize"
            | "sort"
            | "valuemax"
            | "valuemin"
            | "valuenow"
            | "valuetext" => true,
            _ => false,
        };
    }
    !matches!(
        name.as_str(),
        "href"
            | "src"
            | "srcset"
            | "srcdoc"
            | "poster"
            | "background"
            | "action"
            | "formaction"
            | "ping"
            | "manifest"
            | "archive"
            | "codebase"
            | "cite"
            | "longdesc"
            | "profile"
            | "attributionsrc"
            | "imagesrcset"
            | "http-equiv"
            | "xmlns"
            | "is"
            | "contenteditable"
            | "autofocus"
            | "accesskey"
    )
}

// SMIL 可以在校验后改写其他属性。只允许给明确的绘图属性赋值，
// 不让动画把静态的文档内引用改成链接、样式、事件或另一个动画目标。
fn animation_target(name: &str) -> bool {
    matches!(
        name,
        "x" | "y"
            | "x1"
            | "x2"
            | "y1"
            | "y2"
            | "cx"
            | "cy"
            | "r"
            | "rx"
            | "ry"
            | "width"
            | "height"
            | "d"
            | "points"
            | "transform"
            | "opacity"
            | "fill"
            | "fill-opacity"
            | "stroke"
            | "stroke-width"
            | "stroke-opacity"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stop-color"
            | "stop-opacity"
            | "offset"
            | "visibility"
            | "color"
            | "font-size"
            | "viewBox"
            | "gradientTransform"
            | "patternTransform"
            | "fx"
            | "fy"
            | "fr"
            | "dx"
            | "dy"
            | "stdDeviation"
            | "baseFrequency"
            | "flood-color"
            | "flood-opacity"
            | "startOffset"
    )
}

fn write_node(node: Node<'_, '_>, depth: usize, out: &mut String) -> Option<bool> {
    let tag = node.tag_name();
    let name = tag.name();
    if depth > MAX_DEPTH
        || out.len() > MAX_BYTES
        || tag.namespace().is_some_and(|ns| ns != SVG)
        || !passive_tag(name)
    {
        return None;
    }
    // 排除空图元和仅含定义的文档。这里只检查必要结构，不评价作品是否符合题意。
    let has = |key| node.attribute(key).is_some_and(|v| !v.trim().is_empty());
    let mut paints = match name {
        "circle" => has("r"),
        "ellipse" => has("rx") || has("ry"),
        "line" => ["x1", "y1", "x2", "y2"].into_iter().any(has),
        "path" => has("d"),
        "polygon" | "polyline" => has("points"),
        "rect" => has("width") && has("height"),
        "use" => true,
        "animate" | "animateTransform" | "animateColor" | "set" => {
            if !animation_target(node.attribute("attributeName")?) {
                return None;
            }
            false
        }
        // 滤镜、渐变等展示元素本身不算可见图元，仍逐一校验属性和所有子节点。
        _ => false,
    };
    out.push('<');
    out.push_str(name);
    if depth == 0 {
        out.push_str(r#" xmlns="http://www.w3.org/2000/svg""#);
    }
    let mut linked = false;
    for attr in node.attributes() {
        let key = attr.name();
        let value = attr.value();
        let xml_attr = attr.namespace() == Some("http://www.w3.org/XML/1998/namespace")
            && matches!(key, "space" | "lang");
        if key == "href" {
            if linked
                || attr.namespace().is_some_and(|ns| ns != XLINK)
                || !matches!(
                    name,
                    "use"
                        | "linearGradient"
                        | "radialGradient"
                        | "pattern"
                        | "textPath"
                        | "mpath"
                        | "animate"
                        | "animateTransform"
                        | "animateMotion"
                        | "animateColor"
                        | "set"
                )
                || !fragment(value)
            {
                return None;
            }
            linked = true;
        } else if (attr.namespace().is_some() && !xml_attr)
            || !passive_attr(key, value)
            || (key.eq_ignore_ascii_case("attributeName") && !animation_target(value))
            || (key != "style" && value.contains(['(', '\\', '@']) && !safe_style(value))
        {
            return None;
        }
        out.push(' ');
        if xml_attr {
            out.push_str("xml:");
        }
        out.push_str(key);
        out.push_str("=\"");
        if key == "style" {
            escape(&css(value)?, out);
        } else {
            escape(value, out);
        }
        out.push('"');
    }
    if name == "use" && !linked {
        return None;
    }
    out.push('>');
    let mut style = String::new();
    for child in node.children() {
        if child.is_comment() {
            continue;
        }
        if child.is_text() {
            let text = child.text()?;
            if name == "style" {
                style.push_str(text);
            } else {
                if matches!(name, "text" | "tspan" | "textPath") && !text.trim().is_empty() {
                    paints = true;
                }
                escape(text, out);
            }
        } else if child.is_element() && name != "style" {
            paints |= write_node(child, depth + 1, out)?;
        } else {
            return None;
        }
    }
    if name == "style" {
        escape(&css(&style)?, out);
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
    Some(
        paints
            && !matches!(
                name,
                "defs" | "symbol" | "pattern" | "marker" | "clipPath" | "mask" | "desc" | "title"
            ),
    )
}
