/**
 * 批量操作单项状态：等待或处理中、成功、明确失败、版本冲突、结果未知（不可自动重发）、
 * 因停止而未执行、冲突核对后由操作者放弃、回读时最新版本已是本次目标值（无需再提交）。
 */
export type BatchState = 'pending' | 'success' | 'failed' | 'conflict' | 'unknown' | 'skipped' | 'abandoned' | 'settled'
