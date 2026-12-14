#!/usr/bin/env bash
set -Eeuo pipefail
umask 0077

# muxrelay 一键安装脚本。
# 默认使用 main 分支的 compose.yaml 与 config.example.yaml，搭配 main 构建的 latest 镜像；
# 设置 MUXRELAY_RELEASE_TAG 时改用该 Release 的部署文件；
# 已存在 deploy/config.yaml 时保留部署文件、容器和本地镜像，只补拉缺失镜像。

REPO="Gululu8023/muxrelay"
declare -A PRESET_OPTIONS=()
for option in INSTALL_DIR MUXRELAY_RELEASE_TAG APP_PORT APP_BIND_ADDRESS ADMIN_USERNAME ADMIN_PASSWORD MUXRELAY_TIMEZONE POSTGRES_HOST_PORT REDIS_HOST_PORT CLIENT_KEYS_FILE IMPORT_ADMIN_USERNAME IMPORT_ADMIN_PASSWORD; do
  if [[ -v "$option" ]]; then
    PRESET_OPTIONS["$option"]=1
  fi
done
MUXRELAY_RELEASE_TAG="${MUXRELAY_RELEASE_TAG:-}"
INSTALL_DIR="${INSTALL_DIR:-$PWD/muxrelay}"
DEPLOY_DIR="${INSTALL_DIR}/deploy"
RUNTIME_DIR="${INSTALL_DIR}/.runtime"

CONFIG_EXAMPLE="${DEPLOY_DIR}/config.example.yaml"
CONFIG_FILE="${DEPLOY_DIR}/config.yaml"
COMPOSE_FILE="${DEPLOY_DIR}/compose.yaml"

ADMIN_PASSWORD="${ADMIN_PASSWORD:-}"
INTERACTIVE=0
TTY_FD=''
CLIENT_KEYS_FILE="${CLIENT_KEYS_FILE:-}"
CLIENT_KEYS_JSON=''

GREEN='\033[1;32m'
YELLOW='\033[1;33m'
RED='\033[1;31m'
CYAN='\033[1;36m'
NC='\033[0m'

log() {
  printf '%b[+]%b %s\n' "$GREEN" "$NC" "$*"
}

info() {
  printf '%b[*]%b %s\n' "$CYAN" "$NC" "$*"
}

warn() {
  printf '%b[!]%b %s\n' "$YELLOW" "$NC" "$*" >&2
}

die() {
  printf '%b[x]%b %s\n' "$RED" "$NC" "$*" >&2
  exit 1
}

on_error() {
  local code=$?

  printf '\n' >&2
  warn "安装或导入未完全完成，退出码：${code}"
  warn "安装目录已保留：${INSTALL_DIR}"
  if [[ -f "$COMPOSE_FILE" ]]; then
    warn "可执行以下命令查看状态："
    printf '    cd %q && docker compose -f deploy/compose.yaml ps\n' "$INSTALL_DIR" >&2
    printf '    cd %q && docker compose -f deploy/compose.yaml logs --tail=200\n' "$INSTALL_DIR" >&2
  fi
  exit "$code"
}
trap on_error ERR

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "缺少命令：$1"
}

run_root() {
  if [[ "$(id -u)" -eq 0 ]]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo "$@"
  else
    die "该步骤需要 root 权限，但系统没有 sudo；请使用 root 用户运行。"
  fi
}

prepare_install_dir() {
  if ! mkdir -p -- "$INSTALL_DIR" 2>/dev/null; then
    run_root install -d -m 0750 -o "$(id -u)" -g "$(id -g)" -- "$INSTALL_DIR"
  fi
  mkdir -p -- "$DEPLOY_DIR"
}

prompt_setting() {
  local name="$1" label="$2" default="$3" secret="${4:-0}"
  local value="${!name:-$default}" answer

  if (( INTERACTIVE )) && [[ -z "${PRESET_OPTIONS[$name]:-}" ]]; then
    if (( secret )); then
      if (( secret == 1 )); then
        printf '%s（留空随机生成）：' "$label" >&"$TTY_FD"
      else
        printf '%s：' "$label" >&"$TTY_FD"
      fi
      IFS= read -r -s answer <&"$TTY_FD" || die "读取终端输入失败。"
      printf '\n' >&"$TTY_FD"
    else
      printf '%s [%s]：' "$label" "$default" >&"$TTY_FD"
      IFS= read -r answer <&"$TTY_FD" || die "读取终端输入失败。"
    fi
    value="${answer:-$default}"
  fi
  printf -v "$name" '%s' "$value"
}

normalize_ip() {
  local address="$1" part left right missing
  local -a parts=() tail=()
  if [[ "$address" == *:* ]]; then
    [[ "$address" =~ ^[0-9A-Fa-f:]+$ && "$address" != *:::* ]] || return 1
    [[ ( "$address" != :* || "$address" == ::* ) && ( "$address" != *: || "$address" == *:: ) ]] || return 1
    if [[ "$address" == *::* ]]; then
      left="${address%%::*}"
      right="${address#*::}"
      [[ "$right" != *::* ]] || return 1
      [[ -z "$left" ]] || IFS=: read -r -a parts <<< "$left"
      [[ -z "$right" ]] || IFS=: read -r -a tail <<< "$right"
      missing=$((8 - ${#parts[@]} - ${#tail[@]}))
      (( missing > 0 )) || return 1
      while (( missing-- > 0 )); do parts+=(0); done
      parts+=("${tail[@]}")
    else
      [[ "$address" != :* && "$address" != *: ]] || return 1
      IFS=: read -r -a parts <<< "$address"
    fi
    (( ${#parts[@]} == 8 )) || return 1
    for part in "${parts[@]}"; do
      [[ "$part" =~ ^[0-9A-Fa-f]{1,4}$ ]] || return 1
      printf '%04x' "$((16#$part))"
    done
  else
    [[ "$address" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || return 1
    IFS=. read -r -a parts <<< "$address"
    for part in "${parts[@]}"; do
      [[ ${#part} -le 3 && ( "$part" == 0 || "$part" != 0* ) ]] && (( 10#$part <= 255 )) || return 1
      printf '%d.' "$((10#$part))"
    done
  fi
}

bindings_overlap() {
  local first="$1" second="$2" first_ip second_ip
  [[ "$first" != '*' && "$second" != '*' ]] || return 0
  first_ip="$(normalize_ip "$first")" || die "无法识别监听地址：${first}"
  second_ip="$(normalize_ip "$second")" || die "无法识别监听地址：${second}"
  [[ "$first_ip" == "$second_ip" ]] && return 0
  # IPv6 通配监听可能同时接收 IPv4；明确的不同 IP 则可以复用端口。
  [[ "$first_ip" == 00000000000000000000000000000000 || "$second_ip" == 00000000000000000000000000000000 ]] && return 0
  [[ "$first" == *:* || "$second" == *:* ]] && return 1
  [[ "$first_ip" == 0.0.0.0. || "$second_ip" == 0.0.0.0. ]]
}

validate_port() {
  local name="$1" value="${!1}" allow_disabled="${2:-0}"
  [[ "$value" =~ ^[0-9]{1,5}$ ]] || die "${name} 必须是 1–65535 的整数（可选映射用 0 关闭）。"
  value="$((10#$value))"
  (( value >= 1 && value <= 65535 || allow_disabled && value == 0 )) \
    || die "${name} 超出有效端口范围。"
  printf -v "$name" '%s' "$value"
}

collect_install_options() {
  local non_interactive="$1"
  # curl | bash 的标准输入仍是脚本；交互只读取控制终端，无终端时直接采用预设和默认值。
  if (( ! non_interactive )) && { exec {TTY_FD}<>/dev/tty; } 2>/dev/null; then
    INTERACTIVE=1
  fi
  prompt_setting INSTALL_DIR '安装目录' "$PWD/muxrelay"
  [[ "$INSTALL_DIR" != *$'\n'* && ! "$INSTALL_DIR" =~ [[:cntrl:]] ]] || die "安装目录不能包含控制字符。"
  [[ "$INSTALL_DIR" == /* ]] || INSTALL_DIR="$PWD/$INSTALL_DIR"
  DEPLOY_DIR="${INSTALL_DIR}/deploy"
  RUNTIME_DIR="${INSTALL_DIR}/.runtime"
  CONFIG_EXAMPLE="${DEPLOY_DIR}/config.example.yaml"
  CONFIG_FILE="${DEPLOY_DIR}/config.yaml"
  COMPOSE_FILE="${DEPLOY_DIR}/compose.yaml"
  if [[ -e "$CONFIG_FILE" ]]; then
    collect_client_key_import 1
    if (( INTERACTIVE )); then exec {TTY_FD}>&-; INTERACTIVE=0; fi
    return 0
  fi

  prompt_setting APP_PORT '应用宿主机访问端口' 8080
  prompt_setting APP_BIND_ADDRESS '应用绑定 IP（0.0.0.0 为所有 IPv4 地址）' 127.0.0.1
  prompt_setting ADMIN_USERNAME '管理员用户名' muxadmin
  prompt_setting ADMIN_PASSWORD '管理员初始密码' '' 1
  prompt_setting MUXRELAY_TIMEZONE 'IANA 时区' Asia/Shanghai
  prompt_setting MUXRELAY_RELEASE_TAG '安装版本（main/latest 或 v版本号）' main
  prompt_setting POSTGRES_HOST_PORT 'PostgreSQL 宿主机端口（0 不映射；仅本机访问）' 0
  prompt_setting REDIS_HOST_PORT 'Redis 宿主机端口（0 不映射；仅本机访问）' 0
  collect_client_key_import 0
  if (( INTERACTIVE )); then
    exec {TTY_FD}>&-
    INTERACTIVE=0
  fi

  validate_port APP_PORT
  validate_port POSTGRES_HOST_PORT 1
  validate_port REDIS_HOST_PORT 1
  normalize_ip "$APP_BIND_ADDRESS" >/dev/null || die "APP_BIND_ADDRESS 必须是有效的 IPv4 或 IPv6 地址。"
  [[ "$ADMIN_USERNAME" =~ [^[:space:]] && ! "$ADMIN_USERNAME" =~ [[:cntrl:]] && "$ADMIN_USERNAME" != *'$'* ]] \
    || die 'ADMIN_USERNAME 不能为空、包含控制字符或 $。'
  [[ "$MUXRELAY_TIMEZONE" =~ ^[A-Za-z0-9_+-]+(/[A-Za-z0-9_+-]+)*$ && -f "/usr/share/zoneinfo/$MUXRELAY_TIMEZONE" \
    && "$MUXRELAY_TIMEZONE" != posix/* && "$MUXRELAY_TIMEZONE" != right/* && "$MUXRELAY_TIMEZONE" != localtime && "$MUXRELAY_TIMEZONE" != posixrules ]] \
    || die "MUXRELAY_TIMEZONE 必须是有效的 IANA 时区；请确认宿主机已安装 tzdata。"
  case "$MUXRELAY_RELEASE_TAG" in
    ''|main|latest) MUXRELAY_RELEASE_TAG='' ;;
    *) resolve_release_tag ;;
  esac
  if [[ -z "$ADMIN_PASSWORD" ]]; then
    ADMIN_PASSWORD="$(openssl rand -hex 16)"
  fi
  validate_admin_password "$ADMIN_PASSWORD"
}

collect_client_key_import() {
  prompt_setting CLIENT_KEYS_FILE '客户端 API Key CSV 文件路径（无表头，名称,key；留空跳过）' ''
  [[ -n "$CLIENT_KEYS_FILE" ]] || return 0
  need_cmd python3
  # 整份 CSV 校验后保留内存快照，避免启动期间源文件变化造成部分导入；不按后缀判断格式。
  CLIENT_KEYS_JSON="$(python3 - "$CLIENT_KEYS_FILE" <<'PY'
import csv
import json
import sys

records = []
names = set()
keys = set()
try:
    with open(sys.argv[1], encoding="utf-8-sig", newline="") as source:
        reader = csv.reader(source, strict=True)
        for index, row in enumerate(reader, 1):
            line = reader.line_num
            if len(row) != 2 or not row[0].strip() or not row[1] or any(not "!" <= char <= "~" for char in row[1]):
                print(f"CSV 第 {index} 条（第 {line} 行）无效：需要非空名称和不含空白的可见 ASCII Key，且仅有两列。", file=sys.stderr)
                sys.exit(1)
            name, key = row
            # 存储按 trim/lower 判重；预检使用同一语义，避免导入一部分后才遇到名称冲突。
            normalized_name = name.strip().lower()
            if normalized_name in names or key in keys:
                print(f"CSV 第 {index} 条（第 {line} 行）的名称或 Key 重复；未执行导入。", file=sys.stderr)
                sys.exit(1)
            names.add(normalized_name)
            keys.add(key)
            records.append({"name": name, "key": key, "line": line})
except (OSError, UnicodeError, csv.Error):
    print("无法读取 UTF-8 CSV，或双引号/列结构无效；未执行导入。", file=sys.stderr)
    sys.exit(1)
print(json.dumps(records, ensure_ascii=False))
PY
)" || die "客户端 API Key CSV 校验失败。"
  if (( $1 )); then
    # 初始化选项不会重置已有账户；导入已有部署必须明确提供当前登录凭据。
    prompt_setting IMPORT_ADMIN_USERNAME '现有管理员用户名（仅供本次导入登录）' muxadmin
    prompt_setting IMPORT_ADMIN_PASSWORD '现有管理员密码（仅供本次导入登录，必填）' '' 2
    [[ -n "$IMPORT_ADMIN_USERNAME" && -n "$IMPORT_ADMIN_PASSWORD" ]] \
      || die "已有部署导入需要 IMPORT_ADMIN_USERNAME 和 IMPORT_ADMIN_PASSWORD。"
  fi
}

import_client_keys() {
  local access_url="$1" existing_config="$2" username password
  if (( existing_config )); then
    username="$IMPORT_ADMIN_USERNAME"; password="$IMPORT_ADMIN_PASSWORD"
  else
    username="$ADMIN_USERNAME"; password="$ADMIN_PASSWORD"
  fi
  # 凭据和 Key 只通过管道进入 Python；Cookie 留在内存，不写临时文件或进程参数。
  python3 - "$access_url" 3< <(printf '%s\0%s\0%s' "$username" "$password" "$CLIENT_KEYS_JSON") <<'PY'
import http.client
import http.cookiejar
import ipaddress
import json
import os
import sys
import urllib.error
import urllib.parse
import urllib.request

access_url = sys.argv[1]
# Cookie 的 HTTP 判定要求规范 Origin：默认端口省略，IPv6 使用压缩形式并保留方括号。
address = urllib.parse.urlsplit(access_url)
host = address.hostname
if ":" in host:
    host = f"[{ipaddress.IPv6Address(host).compressed}]"
origin = f"{address.scheme}://{host}"
if address.port is not None and address.port != {"http": 80, "https": 443}[address.scheme]:
    origin += f":{address.port}"
with os.fdopen(3) as source:
    username, password, snapshot = source.read().split("\0", 2)
records = json.loads(snapshot)
if not records:
    print("客户端 API Key 导入：文件为空，未创建任何 Key。")
    sys.exit(0)

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

# 管理 API 只访问本机发布地址，不继承宿主机代理，也不跟随重定向传送凭据。
opener = urllib.request.build_opener(
    urllib.request.ProxyHandler({}), NoRedirect(),
    urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
)

def post(path, payload):
    request = urllib.request.Request(
        access_url + path, json.dumps(payload).encode("utf-8"),
        {"Content-Type": "application/json", "Origin": origin}, method="POST",
    )
    try:
        response = opener.open(request, timeout=30)
    except urllib.error.HTTPError as error:
        response = error
    except (urllib.error.URLError, OSError, http.client.HTTPException):
        return None, {}
    with response:
        status = response.code
        try:
            body = json.load(response)
        except (ValueError, UnicodeError, OSError, http.client.HTTPException):
            body = {}
    return status, body if isinstance(body, dict) else {}

status, body = post("/api/auth/login", {"mode": "admin", "username": username, "password": password})
if status != 200 or body.get("code") != 200 or not isinstance(body.get("data"), dict) or body["data"].get("role") != "admin":
    print(f"客户端 API Key 导入登录失败；0/{len(records)} 条已创建，部署配置未改动。", file=sys.stderr)
    sys.exit(1)

created = conflicts = failed = unknown = 0
try:
    for index, row in enumerate(records, 1):
        # 与管理端新建表单一致：全部账号、无额外限流/预算、无客户端身份覆盖。
        status, body = post("/api/admin/client-keys/create", {
            "name": row["name"], "customKey": row["key"], "label": None, "groupIds": [],
            "maxConcurrency": 0, "requestsPerMinute": 0, "dailyLimitUsd": "0", "weeklyLimitUsd": "0",
            "providerRequestProfileOverrides": {},
        })
        if status == 201 and body.get("code") == 200:
            created += 1
        elif status == 409 and body.get("code") == 40901:
            conflicts += 1
            print(f"第 {index} 条（CSV 第 {row['line']} 行）名称或 Key 冲突；保留现有配置。", file=sys.stderr)
        else:
            # 超时/5xx 可能发生在提交之后；不重放请求，也不把结果未知记为失败未创建。
            if status is None or status >= 500 or 200 <= status < 300 or status == 408:
                unknown += 1
                reason = "结果未知，请在管理端核对后再重试"
            else:
                failed += 1
                reason = f"请求失败（HTTP {status}）"
            print(f"第 {index} 条（CSV 第 {row['line']} 行）{reason}；已停止后续导入。", file=sys.stderr)
            break
finally:
    status, body = post("/api/auth/logout", {})
    if status != 200 or body.get("code") != 200:
        print("导入会话退出失败，请在管理端检查现有会话。", file=sys.stderr)
remaining = len(records) - created - conflicts - failed - unknown
print(f"客户端 API Key 导入：已创建 {created}，冲突保留 {conflicts}，失败 {failed}，结果未知 {unknown}，未处理 {remaining}。")
sys.exit(1 if conflicts or failed or unknown or remaining else 0)
PY
}

check_port_bindings() {
  local listeners published container_ids state recv send local_address peer rest
  local protocol address port index other
  local -a ids=() addresses=("$APP_BIND_ADDRESS") ports=("$APP_PORT")
  if (( POSTGRES_HOST_PORT )); then addresses+=(127.0.0.1); ports+=("$POSTGRES_HOST_PORT"); fi
  if (( REDIS_HOST_PORT )); then addresses+=(127.0.0.1); ports+=("$REDIS_HOST_PORT"); fi
  need_cmd ss
  listeners="$(ss -H -ltn)"
  container_ids="$(docker ps -q)"
  published=''
  if [[ -n "$container_ids" ]]; then
    mapfile -t ids <<< "$container_ids"
    # 同时检查 Docker 发布，覆盖关闭 userland-proxy、ss 看不到监听套接字的情况。
    published="$(docker inspect --format '{{range $port, $bindings := .NetworkSettings.Ports}}{{range $bindings}}{{printf "%s %s %s\n" $port .HostIp .HostPort}}{{end}}{{end}}' "${ids[@]}")"
  fi
  for index in "${!ports[@]}"; do
    address="${addresses[$index]}"; port="${ports[$index]}"
    for ((other=0; other<index; other++)); do
      if [[ "$port" == "${ports[$other]}" ]] && bindings_overlap "$address" "${addresses[$other]}"; then
        die "所选宿主机端口冲突：${address}:${port}。"
      fi
    done
    while read -r state recv send local_address peer rest; do
      [[ "$local_address" == *":$port" ]] || continue
      local_address="${local_address%:*}"
      local_address="${local_address#[}"; local_address="${local_address%]}"
      local_address="${local_address%%%*}"
      if bindings_overlap "$address" "$local_address"; then
        die "宿主机端口已占用：${address}:${port}；请选择其他端口。"
      fi
    done <<< "$listeners"
    while read -r protocol local_address other; do
      [[ "$protocol" == */tcp && "$other" == "$port" ]] || continue
      if bindings_overlap "$address" "$local_address"; then
        die "Docker 已发布宿主机端口：${address}:${port}；请选择其他端口。"
      fi
    done <<< "$published"
  done
}

resolve_release_tag() {
  [[ "$MUXRELAY_RELEASE_TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]] \
    || die "无法确定有效的发布版本：${MUXRELAY_RELEASE_TAG:-<空>}"
}

download() {
  local url="$1"
  local output="$2"

  curl \
    --fail \
    --location \
    --silent \
    --show-error \
    --retry 3 \
    --connect-timeout 15 \
    --max-time 120 \
    "$url" \
    --output "$output"
}

download_release_files() {
  local base_url

  local source

  if [[ -n "$MUXRELAY_RELEASE_TAG" ]]; then
    resolve_release_tag
    base_url="https://github.com/${REPO}/releases/download/${MUXRELAY_RELEASE_TAG}"
    source="$MUXRELAY_RELEASE_TAG"
  else
    base_url="https://raw.githubusercontent.com/${REPO}/main/deploy"
    source="main"
  fi

  log "下载 ${source} compose.yaml"
  download "${base_url}/compose.yaml" "$COMPOSE_FILE"
  log "下载 ${source} config.example.yaml"
  download "${base_url}/config.example.yaml" "$CONFIG_EXAMPLE"

  grep -q '^name: muxrelay$' "$COMPOSE_FILE" \
    || die "下载到的 compose.yaml 内容异常。"
  grep -q '^schema_version:' "$CONFIG_EXAMPLE" \
    || die "下载到的 config.example.yaml 内容异常。"
}

random_password() {
  openssl rand -hex 24
}

validate_admin_password() {
  local password="$1"
  local normalized

  # 与后端一致，校验时不把首尾空白计入强度；写入配置的密码仍保留原值。
  normalized="${password#"${password%%[![:space:]]*}"}"
  normalized="${normalized%"${normalized##*[![:space:]]}"}"
  if (( ${#normalized} < 12 )); then
    die "ADMIN_PASSWORD 去除首尾空白后至少需要 12 个字符。"
  fi
  if [[ "$password" == *'$'* ]]; then
    die 'ADMIN_PASSWORD 不能包含 $ 字符。'
  fi
  if [[ "$password" =~ [[:cntrl:]] ]]; then
    die "ADMIN_PASSWORD 不能包含换行或其他控制字符。"
  fi
  normalized="${normalized,,}"
  if [[ "$normalized" == "muxrelay" ]]; then
    die "ADMIN_PASSWORD 不能使用常见弱口令。"
  fi
}

yaml_single_quote() {
  local value="${1//\'/\'\'}"
  printf "'%s'" "$value"
}

patch_config() {
  local postgres_password redis_password admin_password
  local postgres_count=0 redis_count=0 admin_count=0
  local username_count=0 timezone_count=0
  local line rendered=''
  local postgres_pattern="^([[:blank:]]*password:[[:blank:]]*&postgres_password[[:blank:]]*)''[[:blank:]]*$"
  local redis_pattern="^([[:blank:]]*password:[[:blank:]]*&redis_password[[:blank:]]*)''[[:blank:]]*$"
  local admin_pattern="^([[:blank:]]*default_password:[[:blank:]]*)''[[:blank:]]*$"
  local username_pattern="^([[:blank:]]*default_username:[[:blank:]]*)'muxadmin'[[:blank:]]*$"
  local timezone_pattern="^([[:blank:]]*timezone:[[:blank:]]*)'Asia/Shanghai'[[:blank:]]*$"

  postgres_password="$(yaml_single_quote "$1")"
  redis_password="$(yaml_single_quote "$2")"
  admin_password="$(yaml_single_quote "$3")"

  # 按模板中的空密码占位替换；先完整检查，再写文件，避免留下半份配置。
  while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ "$line" =~ $postgres_pattern ]]; then
      line="${BASH_REMATCH[1]}${postgres_password}"
      postgres_count=$((postgres_count + 1))
    elif [[ "$line" =~ $redis_pattern ]]; then
      line="${BASH_REMATCH[1]}${redis_password}"
      redis_count=$((redis_count + 1))
    elif [[ "$line" =~ $admin_pattern ]]; then
      line="${BASH_REMATCH[1]}${admin_password}"
      admin_count=$((admin_count + 1))
    elif [[ "$line" =~ $username_pattern ]]; then
      line="${BASH_REMATCH[1]}$(yaml_single_quote "$ADMIN_USERNAME")"
      username_count=$((username_count + 1))
    elif [[ "$line" =~ $timezone_pattern ]]; then
      line="${BASH_REMATCH[1]}$(yaml_single_quote "$MUXRELAY_TIMEZONE")"
      timezone_count=$((timezone_count + 1))
    fi
    rendered+="$line"$'\n'
  done < "$CONFIG_EXAMPLE"

  if (( postgres_count != 1 || redis_count != 1 || admin_count != 1 || username_count != 1 || timezone_count != 1 )); then
    die "config.example.yaml 结构与安装脚本预期不一致，已停止以免生成错误配置。"
  fi
  printf '%s' "$rendered" > "$CONFIG_FILE"
}

patch_compose_ports() {
  local line rendered='' address="$APP_BIND_ADDRESS"
  local postgres_count=0 redis_count=0 app_count=0 ports_count=0
  [[ "$address" != *:* ]] || address="[$address]"
  # 仅改新装文件的宿主机映射；容器网络、健康检查和应用内部端口继续使用模板合同。
  while IFS= read -r line || [[ -n "$line" ]]; do
    case "$line" in
      "    ports:") ports_count=$((ports_count + 1)); continue ;;
      "      - '127.0.0.1:5432:5432'")
        postgres_count=$((postgres_count + 1))
        if (( ! POSTGRES_HOST_PORT )); then continue; fi
        line="    ports:"$'\n'"      - '127.0.0.1:${POSTGRES_HOST_PORT}:5432'"
        ;;
      "      - '127.0.0.1:6379:6379'")
        redis_count=$((redis_count + 1))
        if (( ! REDIS_HOST_PORT )); then continue; fi
        line="    ports:"$'\n'"      - '127.0.0.1:${REDIS_HOST_PORT}:6379'"
        ;;
      "      - '127.0.0.1:8080:8080'")
        app_count=$((app_count + 1))
        line="    ports:"$'\n'"      - '${address}:${APP_PORT}:8080'"
        ;;
    esac
    rendered+="$line"$'\n'
  done < "$COMPOSE_FILE"
  if (( postgres_count != 1 || redis_count != 1 || app_count != 1 || ports_count != 3 )); then
    die "compose.yaml 端口结构与安装脚本预期不一致，已停止以免生成错误部署文件。"
  fi
  printf '%s' "$rendered" > "$COMPOSE_FILE"
}

prepare_images() {
  local existing_config="$1"
  local images image

  if [[ "$existing_config" -eq 0 ]]; then
    log "拉取容器镜像"
    (
      cd "$INSTALL_DIR"
      docker compose -f deploy/compose.yaml pull
    )
    return
  fi

  log "复用本地容器镜像，只补拉缺失镜像"
  images="$(
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml config --images
  )"
  # Compose 的 missing 策略仍会拉取 latest；显式检查缓存，避免重复安装变成升级。
  while IFS= read -r image; do
    if ! docker image inspect "$image" >/dev/null 2>&1; then
      info "本地缺少镜像，按当前部署文件拉取：${image}"
      docker pull "$image"
    fi
  done <<< "$images"
}

service_user_ids() {
  local service="$1"
  local user="$2"
  local uid
  local gid
  local image_policy

  # 旧版 Compose run 不支持 --pull；临时覆盖拉取策略，避免读取 UID/GID 时更新 latest。
  image_policy="$(printf 'services:\n  %s:\n    pull_policy: never\n' "$service")"

  uid="$(
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml -f - run --rm --no-deps -T --entrypoint id "$service" -u "$user" <<< "$image_policy"
  )"
  gid="$(
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml -f - run --rm --no-deps -T --entrypoint id "$service" -g "$user" <<< "$image_policy"
  )"

  [[ "$uid" =~ ^[0-9]+$ ]] || die "无法读取 ${service} 容器用户 ${user} 的 UID。"
  [[ "$gid" =~ ^[0-9]+$ ]] || die "无法读取 ${service} 容器用户 ${user} 的 GID。"
  printf '%s:%s\n' "$uid" "$gid"
}

fix_runtime_permissions() {
  local postgres_ids
  local redis_ids
  local app_ids
  local app_gid

  log "读取容器用户 UID/GID"
  postgres_ids="$(service_user_ids postgres postgres)"
  redis_ids="$(service_user_ids redis redis)"
  app_ids="$(service_user_ids muxrelay muxrelay)"
  app_gid="${app_ids#*:}"

  info "PostgreSQL postgres = ${postgres_ids}"
  info "Redis redis         = ${redis_ids}"
  info "muxrelay muxrelay  = ${app_ids}"

  log "设置运行目录权限"
  run_root chown -R "$postgres_ids" -- "${RUNTIME_DIR}/postgres"
  run_root chmod 0750 -- "${RUNTIME_DIR}/postgres"
  run_root chown -R "$redis_ids" -- "${RUNTIME_DIR}/redis"
  run_root chmod 0750 -- "${RUNTIME_DIR}/redis"

  # 只设置顶层目录，保留应用创建的私有目录与文件的所有权，确保重复安装后仍可读写
  run_root chown "$(id -u):${app_gid}" -- "${RUNTIME_DIR}/data" "${RUNTIME_DIR}/logs"
  run_root chmod 0770 -- "${RUNTIME_DIR}/data" "${RUNTIME_DIR}/logs"
  run_root chown "$(id -u):${app_gid}" -- "$CONFIG_FILE"
  run_root chmod 0640 -- "$CONFIG_FILE"
}

resolve_access_url() {
  local address

  address="$(
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml port --index 1 muxrelay 8080
  )"
  # 按实际发布端口检查；多地址取首个，通配监听地址改成本机可访问的回环地址。
  address="${address%%$'\n'*}"
  case "$address" in
    0.0.0.0:*) address="127.0.0.1:${address##*:}" ;;
    \[::\]:*) address="[::1]:${address##*:}" ;;
  esac
  printf 'http://%s\n' "$address"
}

check_health() {
  local access_url="$1"
  local status

  status="$(curl \
    --silent \
    --noproxy '*' \
    --output /dev/null \
    --write-out '%{http_code}' \
    --max-time 10 \
    "${access_url}/healthz" || true)"
  [[ "$status" == "204" ]]
}

main() {
  local existing_config=0
  local non_interactive=0 argument
  local import_failed=0
  local postgres_password
  local redis_password
  local access_url
  local -a up_options=(--pull never --wait-timeout 600)

  for argument in "$@"; do
    case "$argument" in
      --non-interactive) non_interactive=1 ;;
      --help|-h)
        printf '%s\n' '用法：bash install.sh [--non-interactive]' \
          '有控制终端时交互；环境变量预设的选项不再询问，无终端时使用默认值。' \
          '选项：INSTALL_DIR、APP_PORT、APP_BIND_ADDRESS、ADMIN_USERNAME、ADMIN_PASSWORD、' \
          '      MUXRELAY_TIMEZONE、MUXRELAY_RELEASE_TAG、POSTGRES_HOST_PORT、REDIS_HOST_PORT、' \
          '      CLIENT_KEYS_FILE；已有部署导入用 IMPORT_ADMIN_USERNAME / IMPORT_ADMIN_PASSWORD。'
        return 0
        ;;
      *) die "未知参数：${argument}（使用 --help 查看用法）。" ;;
    esac
  done

  printf '\n'
  printf '%s\n' '============================================='
  printf '%s\n' ' muxrelay 一键部署'
  printf '%s\n' ' 新安装默认使用 main 分支的部署文件与 latest 镜像'
  printf '%s\n' '============================================='
  printf '\n'

  [[ "$(uname -s)" == "Linux" ]] || die "此脚本仅支持 Linux。"
  need_cmd curl
  need_cmd docker
  need_cmd install
  need_cmd openssl

  docker info >/dev/null 2>&1 \
    || die "Docker daemon 不可用；请先安装、启动 Docker，并确认当前用户可以访问。"
  docker compose version >/dev/null 2>&1 \
    || die "未检测到 Docker Compose v2；请确保 'docker compose' 可用。"
  docker compose up --help | grep -- '--wait-timeout' >/dev/null \
    || die "Docker Compose 版本过旧，请升级到支持 --wait-timeout 的版本。"

  collect_install_options "$non_interactive"
  if [[ -e "$CONFIG_FILE" ]]; then
    existing_config=1
    [[ -f "$COMPOSE_FILE" && -f "$CONFIG_EXAMPLE" ]] \
      || die "已有 config.yaml，但 compose.yaml 或 config.example.yaml 缺失。"
    warn "发现已有配置：${CONFIG_FILE}"
    info "将保留现有部署文件、容器和本地镜像；缺失镜像按当前部署文件补拉。"
    # 即使本地 latest 被其他命令更新，也不在重复安装时替换现有容器。
    up_options+=(--no-recreate)
    info "本次端口、绑定地址、用户名、密码、时区和版本选项均不修改已有配置。"
  else
    check_port_bindings
    prepare_install_dir
    download_release_files
    postgres_password="$(random_password)"
    redis_password="$(random_password)"
    log "写入部署端口和初始配置"
    patch_compose_ports
    patch_config "$postgres_password" "$redis_password" "$ADMIN_PASSWORD"
  fi

  log "创建运行目录"
  mkdir -p -- \
    "${RUNTIME_DIR}/postgres" \
    "${RUNTIME_DIR}/redis" \
    "${RUNTIME_DIR}/data" \
    "${RUNTIME_DIR}/logs"

  log "验证 Docker Compose 配置"
  (
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml config --quiet
  )

  prepare_images "$existing_config"

  fix_runtime_permissions

  log "启动服务"
  (
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml up -d --no-build --wait "${up_options[@]}"
  )

  log "检查容器状态"
  (
    cd "$INSTALL_DIR"
    docker compose -f deploy/compose.yaml ps
  )

  access_url="$(resolve_access_url)"
  info "验证健康检查接口：${access_url}/healthz"
  if ! check_health "$access_url"; then
    warn "Compose 已启动，但 ${access_url}/healthz 未返回 204。"
    warn "最近日志："
    (
      cd "$INSTALL_DIR"
      docker compose -f deploy/compose.yaml logs --tail=100 muxrelay
    ) || true
    return 1
  fi

  if [[ -n "$CLIENT_KEYS_FILE" ]] && ! import_client_keys "$access_url" "$existing_config"; then
    import_failed=1
    warn "服务部署和健康检查已完成，但客户端 API Key 导入未全部成功；请按条目位置核对。"
  fi

  printf '\n'
  printf '%b%s%b\n' "$GREEN" '=============================================' "$NC"
  printf '%b%s%b\n' "$GREEN" ' 部署完成' "$NC"
  printf '%b%s%b\n' "$GREEN" '=============================================' "$NC"
  printf '\n'
  printf '访问地址：      %s\n' "$access_url"
  if [[ "$existing_config" -eq 0 ]]; then
    printf '管理员用户名：  %s\n' "$ADMIN_USERNAME"
    printf '管理员密码：    %s\n' "$ADMIN_PASSWORD"
  else
    printf '管理员用户名：  沿用现有账户\n'
    printf '管理员密码：    未更改\n'
  fi
  printf '安装目录：      %s\n' "$INSTALL_DIR"
  printf '配置文件：      %s\n' "$CONFIG_FILE"
  printf '\n'
  printf '常用命令：\n'
  printf '  cd %q\n' "$INSTALL_DIR"
  printf '  docker compose -f deploy/compose.yaml ps\n'
  printf '  docker compose -f deploy/compose.yaml logs -f muxrelay\n'
  printf '  docker compose -f deploy/compose.yaml restart muxrelay\n'
  printf '  docker compose -f deploy/compose.yaml down\n'
  printf '\n'
  if [[ "$existing_config" -eq 0 ]]; then
    printf '%b请立即保存管理员密码。%b\n' "$YELLOW" "$NC"
  fi
  printf '%b%s%b\n' "$YELLOW" \
    '访问地址以现有 Compose 发布配置为准；公网访问请配置 HTTPS 反向代理。' "$NC"
  printf '\n'
  return "$import_failed"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
