#!/usr/bin/env bash
set -Eeuo pipefail

# 隔离安装器回归检查：只渲染临时文件，Docker 生命周期操作全部替身，不启动服务。
DEPLOY_SOURCE="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
TEST_ROOT="$(mktemp -d)"
trap 'rm -rf -- "$TEST_ROOT"' EXIT
for option in INSTALL_DIR MUXRELAY_RELEASE_TAG APP_PORT APP_BIND_ADDRESS ADMIN_USERNAME ADMIN_PASSWORD MUXRELAY_TIMEZONE POSTGRES_HOST_PORT REDIS_HOST_PORT CLIENT_KEYS_FILE IMPORT_ADMIN_USERNAME IMPORT_ADMIN_PASSWORD; do
  unset "$option"
done
# shellcheck source=deploy/install.sh
source "$DEPLOY_SOURCE/install.sh"
trap 'printf "安装器测试失败，行号：%s\n" "$LINENO" >&2; exit 1' ERR

assert_contains() { grep -Fq -- "$2" "$1"; }
assert_absent() { ! grep -Fq -- "$2" "$1"; }
expect_failure() {
  if ( "$@" ) >"$TEST_ROOT/failure.log" 2>&1; then
    printf '预期失败却成功：%s\n' "$1" >&2
    exit 1
  fi
}

test_options_and_rendering() (
  INSTALL_DIR="$TEST_ROOT/rendered install"
  APP_PORT=18080 APP_BIND_ADDRESS=::1 ADMIN_USERNAME="o'admin"
  ADMIN_PASSWORD="test-password-'quoted" MUXRELAY_TIMEZONE=UTC MUXRELAY_RELEASE_TAG=latest
  POSTGRES_HOST_PORT=15432 REDIS_HOST_PORT=0
  collect_install_options 1
  [[ "$MUXRELAY_RELEASE_TAG" == '' && "$INTERACTIVE" == 0 ]]
  prepare_install_dir
  cp -- "$DEPLOY_SOURCE/config.example.yaml" "$CONFIG_EXAMPLE"
  cp -- "$DEPLOY_SOURCE/compose.yaml" "$COMPOSE_FILE"
  patch_compose_ports
  patch_config 'postgres-test-password' 'redis-test-password' "$ADMIN_PASSWORD"
  assert_contains "$CONFIG_FILE" "default_username: 'o''admin'"
  assert_contains "$CONFIG_FILE" "default_password: 'test-password-''quoted'"
  assert_contains "$CONFIG_FILE" "timezone: 'UTC'"
  assert_contains "$COMPOSE_FILE" "'[::1]:18080:8080'"
  assert_contains "$COMPOSE_FILE" "'127.0.0.1:15432:5432'"
  assert_absent "$COMPOSE_FILE" '6379:6379'
  assert_contains "$COMPOSE_FILE" 'http://127.0.0.1:8080/healthz'
  assert_contains "$COMPOSE_FILE" 'muxrelay:latest'
  # Compose 解析只读且不需要启动容器；有 CLI 时同时验证生成文件的真实语法。
  if command -v docker >/dev/null 2>&1; then
    (cd "$INSTALL_DIR" && docker compose -f deploy/compose.yaml config --quiet)
  fi
)

test_validation_and_conflicts() (
  APP_PORT=8080 APP_BIND_ADDRESS=127.0.0.1 POSTGRES_HOST_PORT=0 REDIS_HOST_PORT=0
  docker() {
    case "$*" in
      'ps -q') [[ -z "${TEST_PUBLISHED:-}" ]] || printf 'test-container\n' ;;
      inspect*) printf '%s\n' "${TEST_PUBLISHED:-}" ;;
      *) return 1 ;;
    esac
  }
  ss() { printf '%s\n' "${TEST_LISTENERS:-}"; }
  APP_PORT=invalid; expect_failure validate_port APP_PORT
  APP_PORT=0; expect_failure validate_port APP_PORT
  APP_PORT=65536; expect_failure validate_port APP_PORT
  APP_PORT=008080; expect_failure validate_port APP_PORT
  APP_PORT=8080
  expect_failure normalize_ip '127.0.0.999'
  expect_failure normalize_ip '127.00.0.1'
  expect_failure normalize_ip '2001:db8:::1'
  expect_failure normalize_ip '2001::db8:'
  expect_failure normalize_ip ':1:2:3:4:5:6:7'
  [[ "$(normalize_ip ::1)" == "$(normalize_ip 0:0:0:0:0:0:0:1)" ]]
  TEST_LISTENERS='LISTEN 0 128 192.0.2.5:8080 0.0.0.0:*'
  check_port_bindings
  TEST_LISTENERS='LISTEN 0 128 127.0.0.1:8080 0.0.0.0:*'
  expect_failure check_port_bindings
  TEST_LISTENERS='LISTEN 0 128 0.0.0.0:8080 0.0.0.0:*'
  expect_failure check_port_bindings
  TEST_LISTENERS=''
  TEST_PUBLISHED='8080/tcp 192.0.2.5 8080'
  check_port_bindings
  TEST_PUBLISHED='8080/tcp 0.0.0.0 8080'
  expect_failure check_port_bindings
  TEST_PUBLISHED='8080/udp 127.0.0.1 8080'
  check_port_bindings
  TEST_PUBLISHED=''
  POSTGRES_HOST_PORT=8080
  expect_failure check_port_bindings
  APP_BIND_ADDRESS=192.0.2.5
  check_port_bindings
  APP_BIND_ADDRESS=::1 POSTGRES_HOST_PORT=0
  TEST_PUBLISHED='8080/tcp 0:0:0:0:0:0:0:1 8080'
  expect_failure check_port_bindings
  INSTALL_DIR="$TEST_ROOT/invalid-options" MUXRELAY_TIMEZONE='../etc/passwd'
  expect_failure collect_install_options 1
  MUXRELAY_TIMEZONE=UTC ADMIN_USERNAME='   '
  expect_failure collect_install_options 1
  ADMIN_USERNAME=muxadmin MUXRELAY_RELEASE_TAG='v1.2.3/invalid'
  expect_failure collect_install_options 1
)

test_install_and_repeat() (
  local event_log="$TEST_ROOT/events" download_log="$TEST_ROOT/downloads"
  INSTALL_DIR="$TEST_ROOT/repeated"
  APP_PORT=18081 APP_BIND_ADDRESS=127.0.0.1 ADMIN_USERNAME=test-admin
  ADMIN_PASSWORD='initial-test-password' MUXRELAY_TIMEZONE=UTC MUXRELAY_RELEASE_TAG=v1.2.3
  POSTGRES_HOST_PORT=0 REDIS_HOST_PORT=0
  # 记录真实 main 流程发出的命令，证明重复安装没有下载、拉新镜像或重建容器。
  docker() {
    printf '%s\n' "$*" >> "$event_log"
    case "$*" in
      info|'compose version'|'ps -q'|'image inspect '*|'compose -f deploy/compose.yaml config --quiet'|'compose -f deploy/compose.yaml pull'|'compose -f deploy/compose.yaml ps'|'compose -f deploy/compose.yaml up -d '*) ;;
      'compose up --help') printf '%s\n' '--wait-timeout' ;;
      'compose -f deploy/compose.yaml config --images') printf '%s\n' 'test/image:existing' ;;
      'compose -f deploy/compose.yaml port --index 1 muxrelay 8080') printf '%s\n' '127.0.0.1:18081' ;;
      *) return 1 ;;
    esac
  }
  ss() { :; }
  curl() { printf '204'; }
  fix_runtime_permissions() { :; }
  download() {
    printf '%s\n' "$1" >> "$download_log"
    cp -- "$DEPLOY_SOURCE/${1##*/}" "$2"
  }
  main --non-interactive >"$TEST_ROOT/first.log"
  assert_contains "$download_log" '/releases/download/v1.2.3/compose.yaml'
  assert_contains "$COMPOSE_FILE" "'127.0.0.1:18081:8080'"
  assert_absent "$COMPOSE_FILE" '5432:5432'
  assert_absent "$COMPOSE_FILE" '6379:6379'
  cp -- "$CONFIG_FILE" "$TEST_ROOT/config-before"
  cp -- "$COMPOSE_FILE" "$TEST_ROOT/compose-before"
  : > "$event_log"
  : > "$download_log"
  APP_PORT=invalid APP_BIND_ADDRESS=invalid ADMIN_USERNAME=changed ADMIN_PASSWORD=short
  MUXRELAY_TIMEZONE=invalid MUXRELAY_RELEASE_TAG=invalid POSTGRES_HOST_PORT=5432 REDIS_HOST_PORT=6379
  main --non-interactive >"$TEST_ROOT/repeated.log" 2>&1
  cmp -- "$CONFIG_FILE" "$TEST_ROOT/config-before"
  cmp -- "$COMPOSE_FILE" "$TEST_ROOT/compose-before"
  [[ ! -s "$download_log" ]]
  assert_contains "$event_log" 'image inspect test/image:existing'
  assert_contains "$event_log" 'up -d --no-build --wait --pull never --wait-timeout 600 --no-recreate'
  assert_absent "$event_log" 'compose -f deploy/compose.yaml pull'
  assert_absent "$event_log" 'pull test/'
  assert_absent "$event_log" 'ps -q'
  assert_absent "$TEST_ROOT/repeated.log" 'initial-test-password'
)

test_csv_import() (
  need_cmd python3
  CLIENT_KEYS_FILE="$TEST_ROOT/keys-without-extension"
  printf '\357\273\277"Team, one",old-key-one\nTeam two,old-key-two\n' > "$CLIENT_KEYS_FILE"
  collect_client_key_import 0
  [[ "$CLIENT_KEYS_JSON" == *'Team, one'* && "$CLIENT_KEYS_JSON" == *'old-key-two'* ]]
  # 文件变化不改变已通过全量校验的快照。
  printf 'bad input' > "$CLIENT_KEYS_FILE"
  mkdir -p "$TEST_ROOT/http-mock"
  cat > "$TEST_ROOT/http-mock/sitecustomize.py" <<'PY'
import io
import json
import os
import sys
import urllib.error
import urllib.request

class Response(io.BytesIO):
    def __init__(self, status, body):
        super().__init__(json.dumps(body).encode())
        self.code = status

class Opener:
    def __init__(self):
        self.created = 0

    def open(self, request, timeout):
        assert timeout == 30
        assert request.get_header("Origin") == os.environ.get("MOCK_EXPECTED_ORIGIN", "http://127.0.0.1:18080")
        assert not any("old-key" in arg or "test-password" in arg for arg in sys.argv)
        with open(os.environ["MOCK_HTTP_LOG"], "a") as log:
            log.write(request.selector + "\n")
        payload = json.loads(request.data)
        if request.selector == "/api/auth/login":
            assert payload == {"mode": "admin", "username": "test-admin", "password": "test-password"}
            if os.environ.get("MOCK_LOGIN_FAILURE"):
                return Response(401, {"code": 40102})
            return Response(200, {"code": 200, "data": {"role": "admin"}})
        if request.selector == "/api/auth/logout":
            return Response(200, {"code": 200})
        assert request.selector == "/api/admin/client-keys/create"
        self.created += 1
        assert payload == {
            "name": ["Team, one", "Team two"][self.created - 1],
            "customKey": ["old-key-one", "old-key-two"][self.created - 1],
            "label": None, "groupIds": [], "maxConcurrency": 0, "requestsPerMinute": 0,
            "dailyLimitUsd": "0", "weeklyLimitUsd": "0", "providerRequestProfileOverrides": {},
        }
        failure = os.environ.get("MOCK_FAILURE")
        if failure and self.created == int(os.environ.get("MOCK_FAILURE_AT", "2")):
            if failure == "transport":
                raise urllib.error.URLError("network unavailable")
            status = int(failure)
            raise urllib.error.HTTPError(request.full_url, status, "hidden", {}, io.BytesIO(json.dumps({"code": 40901 if status == 409 else 50001}).encode()))
        return Response(201, {"code": 200, "data": {"plaintextKey": "old-key-is-never-printed"}})

def build_opener(*handlers):
    assert any(isinstance(handler, urllib.request.ProxyHandler) and handler.proxies == {} for handler in handlers)
    redirect = next(handler for handler in handlers if isinstance(handler, urllib.request.HTTPRedirectHandler))
    assert redirect.redirect_request(None, None, 302, None, None, "http://other-host") is None
    assert any(isinstance(handler, urllib.request.HTTPCookieProcessor) for handler in handlers)
    return Opener()

urllib.request.build_opener = build_opener
PY
  export PYTHONPATH="$TEST_ROOT/http-mock" MOCK_HTTP_LOG="$TEST_ROOT/http-events"
  # 即使设置了宿主机代理，本地登录/导入也显式绕过；替身同时断言禁用自动重定向。
  export http_proxy='http://127.0.0.1:1' https_proxy='http://127.0.0.1:1'
  ADMIN_USERNAME=test-admin ADMIN_PASSWORD=test-password
  import_client_keys http://127.0.0.1:18080 0 > "$TEST_ROOT/import-success.log"
  assert_contains "$TEST_ROOT/import-success.log" '已创建 2，冲突保留 0，失败 0，结果未知 0，未处理 0'
  assert_absent "$TEST_ROOT/import-success.log" 'old-key'
  assert_contains "$MOCK_HTTP_LOG" '/api/auth/logout'
  export MOCK_EXPECTED_ORIGIN=http://127.0.0.1
  import_client_keys http://127.0.0.1:80 0 > "$TEST_ROOT/import-port80.log"
  assert_contains "$TEST_ROOT/import-port80.log" '已创建 2'
  export MOCK_EXPECTED_ORIGIN='http://[::1]'
  import_client_keys 'http://[0:0:0:0:0:0:0:1]:80' 0 > "$TEST_ROOT/import-ipv6-port80.log"
  assert_contains "$TEST_ROOT/import-ipv6-port80.log" '已创建 2'
  export MOCK_EXPECTED_ORIGIN='http://[::1]:18080'
  import_client_keys 'http://[0:0:0:0:0:0:0:1]:18080' 0 > "$TEST_ROOT/import-ipv6.log"
  assert_contains "$TEST_ROOT/import-ipv6.log" '已创建 2'
  unset MOCK_EXPECTED_ORIGIN
  export MOCK_FAILURE=409
  expect_failure import_client_keys http://127.0.0.1:18080 0
  assert_contains "$TEST_ROOT/failure.log" '第 2 条（CSV 第 2 行）'
  assert_contains "$TEST_ROOT/failure.log" '已创建 1，冲突保留 1'
  assert_absent "$TEST_ROOT/failure.log" 'old-key'
  export MOCK_FAILURE=500 MOCK_FAILURE_AT=1
  expect_failure import_client_keys http://127.0.0.1:18080 0
  assert_contains "$TEST_ROOT/failure.log" '结果未知 1，未处理 1'
  export MOCK_FAILURE=transport
  expect_failure import_client_keys http://127.0.0.1:18080 0
  assert_contains "$TEST_ROOT/failure.log" '结果未知 1，未处理 1'
  unset MOCK_FAILURE MOCK_FAILURE_AT
  export MOCK_LOGIN_FAILURE=1
  : > "$MOCK_HTTP_LOG"
  expect_failure import_client_keys http://127.0.0.1:18080 0
  assert_absent "$MOCK_HTTP_LOG" '/api/admin/client-keys/create'
  unset MOCK_LOGIN_FAILURE
  IMPORT_ADMIN_USERNAME=test-admin IMPORT_ADMIN_PASSWORD=test-password
  ADMIN_USERNAME=ignored ADMIN_PASSWORD=ignored
  import_client_keys http://127.0.0.1:18080 1 > "$TEST_ROOT/import-existing.log"
  printf 'Team,key-a\n team ,key-b\n' > "$CLIENT_KEYS_FILE"
  : > "$MOCK_HTTP_LOG"
  expect_failure collect_client_key_import 0
  assert_contains "$TEST_ROOT/failure.log" '第 2 条'
  [[ ! -s "$MOCK_HTTP_LOG" ]]
  unset PYTHONPATH
  printf 'valid,old-key-one\ninvalid,key with spaces\n' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  assert_contains "$TEST_ROOT/failure.log" '第 2 条'
  printf 'one,key-one\ntwo,key-one\n' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  printf 'one,key-one,extra\n' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  printf '"unclosed,key-one\n' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  printf 'one,nonascii-\344\270\255\346\226\207\n' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  printf '\377\376' > "$CLIENT_KEYS_FILE"
  expect_failure collect_client_key_import 0
  printf 'one,key-one\n' > "$CLIENT_KEYS_FILE"
  IMPORT_ADMIN_PASSWORD=''
  expect_failure collect_client_key_import 1
)

test_options_and_rendering
test_validation_and_conflicts
test_install_and_repeat
test_csv_import
# 控制终端与脚本 stdin 分离，覆盖真实提示顺序、隐藏密码和 curl | bash 的输入边界。
python3 - "$DEPLOY_SOURCE" "$TEST_ROOT" <<'PY'
import os
import pty
import select
import shlex
import signal
import time
import sys

read_fd, write_fd = os.pipe()
child, terminal = pty.fork()
if child == 0:
    os.close(write_fd)
    os.dup2(read_fd, 0)
    os.close(read_fd)
    os.execvp("bash", ["bash"])
os.close(read_fd)
script = f'source {shlex.quote(sys.argv[1] + "/install.sh")}\ncollect_install_options 0\n'
script += '[[ "$APP_PORT" == 18082 && "$APP_BIND_ADDRESS" == 0.0.0.0 && "$ADMIN_USERNAME" == tty-admin && "$ADMIN_PASSWORD" == hidden-test-password && "$MUXRELAY_TIMEZONE" == UTC ]]\n'
script += 'IFS= read -r sentinel\nscript-stdin\n[[ "$sentinel" == script-stdin ]]\nprintf "tty-check-passed\\n"\n'
os.write(write_fd, script.encode())
os.close(write_fd)
answers = [sys.argv[2] + "/tty-install", "18082", "0.0.0.0", "tty-admin", "hidden-test-password", "UTC", "main", "0", "0", ""]
output = b""
sent = 0
deadline = time.monotonic() + 10
try:
    while time.monotonic() < deadline:
        if select.select([terminal], [], [], 0.1)[0]:
            try:
                data = os.read(terminal, 4096)
            except OSError:
                break
            if not data:
                break
            output += data
            while output.decode(errors="replace").count("：") > sent and sent < len(answers):
                # 等待 read -s 设置终端属性，避免将写入速度的竞争误当作密码回显。
                time.sleep(0.02)
                os.write(terminal, (answers[sent] + "\n").encode())
                sent += 1
        finished, status = os.waitpid(child, os.WNOHANG)
        if finished:
            child = 0
            assert os.waitstatus_to_exitcode(status) == 0
            break
    assert sent == len(answers) and b"tty-check-passed" in output
    assert b"hidden-test-password" not in output
finally:
    os.close(terminal)
    if child:
        finished, _ = os.waitpid(child, os.WNOHANG)
        if not finished:
            os.kill(child, signal.SIGKILL)
            os.waitpid(child, 0)
PY
# 脚本内容仍占用 stdin、且没有控制终端时，选项收集必须直接采用默认值。
timeout 10 setsid --wait bash -c '
  source "$1/install.sh"
  INSTALL_DIR="$2/no-tty"
  collect_install_options 0
  [[ "$APP_PORT" == 8080 && "$APP_BIND_ADDRESS" == 127.0.0.1 && "$ADMIN_USERNAME" == muxadmin && "$MUXRELAY_TIMEZONE" == Asia/Shanghai && "$POSTGRES_HOST_PORT" == 0 && "$REDIS_HOST_PORT" == 0 && -n "$ADMIN_PASSWORD" ]]
  IFS= read -r sentinel
  [[ "$sentinel" == script-stdin ]]
' bash "$DEPLOY_SOURCE" "$TEST_ROOT" <<< script-stdin
printf '%s\n' '安装器隔离回归检查通过。'
