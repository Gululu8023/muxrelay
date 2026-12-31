import { computed, nextTick, onScopeDispose, reactive, ref, shallowRef, watch } from 'vue'
import { ApiError } from '@/api/request'
import { getAccounts, type Account } from '@/api/modules/accounts'
import { quality, type Draft, type Level, type Model, type Project, type Question, type Run, type Task } from '@/api/modules/quality'
import { useConfirm } from '@/composables/useConfirm'
import { PENDING_QUALITY_CHECK, useTaskState } from '@/composables/useTaskState'
import { useToast } from '@/composables/useToast'
import { t } from '@/i18n'
import { PROMPT_LIMIT, formatOf, presetOf, topicOf, type Topic } from './drawing'
import { accountName, batchOf, failureText, isActive, PROJECTS, providerName, shortName, summaryOf, type Sheet, type Verdict } from './present'
import { useCheck } from './useCheck'

export type Provider = 'openai' | 'anthropic'
export const PARALLEL = [1, 3, 5, 10], COMPARE_LIMIT = 6
const LIMIT = 100, PAGE = 100, REMEMBER = 'muxrelay-quality-parallel'
// 服务端保留题目 15 分钟，提前 1 分钟视为过期。
const DRAFT_TTL = 14 * 60_000
const ATTENTION: Verdict[] = ['retest', 'failed', 'interrupted', 'unknown']
interface Catalog { models: Model[], accounts: Account[], ready: boolean, error: string }
/** from 为题目来源的检测，过期后据此重新载入同一套题 */
interface Prepared { draft: Draft, expires: number, from?: string }

/** 检测页面的状态。左侧选择的项目和账号决定右侧显示什么，屏幕上是什么题，开始后就测什么题。 */
export function useBench() {
  const tray = useTaskState(), { push } = useToast(), { confirm } = useConfirm()
  const providers: Provider[] = ['openai', 'anthropic']
  const saved = Number(localStorage.getItem(REMEMBER))
  const s = reactive({
    /** 当前项目，既决定测什么，也决定右侧和账号列表显示什么 */
    project: 'dubias' as Project,
    provider: providers[0]!, model: '', effort: '', account: '',
    parallel: PARALLEL.includes(saved) ? saved : 3, level: 'quick' as Level,
    /** 已换成新题目、尚未检测的项目 */
    fresh: [] as Project[],
    /** 仅当明确载入历史题目时保留原任务编号，预览过期后仍按同一来源出题。 */
    reused: '',
    topic: 'community' as Topic, custom: '',
    /** 是否正在对比，以及参与对比的账号。放大某一幅时保留账号，便于返回 */
    compare: false, versus: [] as string[],
    picked: [] as string[],
    /** 最近一次提交的账号排在列表最前，检测期间顺序不变 */
    front: [] as string[],
  })
  // account 是取消勾选后恢复浏览的账号，勾选期间不展示它的历史、实时事件或作品。
  const selecting = computed(() => s.picked.length > 0)
  let disposed = false, context = 0, openingView = 0
  // 异步读取或提交期间切项目、切题、换账号，旧请求只能影响原任务，不能改写新视图。
  watch(() => [s.provider, s.model, s.effort, s.account, s.project, s.topic, s.custom,
    s.level, s.parallel, s.reused, s.compare, s.fresh, ...s.picked], () => { context++ }, { flush: 'sync' })
  onScopeDispose(() => { disposed = true; context++; openingView++; recentRequest?.abort(); feedRequest?.abort() })

  // 模型与账号
  const catalog = reactive<Record<Provider, Catalog>>({
    openai: { models: [], accounts: [], ready: false, error: '' },
    anthropic: { models: [], accounts: [], ready: false, error: '' },
  })
  const opening: Partial<Record<Provider, Promise<void>>> = {}
  async function readAccounts(provider: Provider) {
    const rows: Account[] = []
    for (let page = 1; !disposed; page++) {
      const data = await getAccounts({ provider, page, pageSize: PAGE, status: 'normal' }, { silent: true })
      rows.push(...data.items.filter(a => a.capabilities.qualityCheck))
      if (page >= data.page.totalPages) break
    }
    return rows
  }
  async function readCatalog(provider: Provider): Promise<Catalog> {
    const [options, accounts] = await Promise.all([quality.options(provider), readAccounts(provider)])
    return { models: options.models, accounts, ready: true, error: '' }
  }
  function openCatalog(provider: Provider) {
    if (catalog[provider].ready) return Promise.resolve()
    return opening[provider] ??= (async () => {
      catalog[provider].error = ''
      try {
        const next = await readCatalog(provider)
        const upstream = spec.value?.upstreamModel
        catalog[provider] = next
        // 目录一旦刷新，立即核对原选择，不能等另一个平台或历史记录请求结束后才禁止提交。
        if (!disposed && provider === s.provider && s.model) reconcile(upstream)
      } catch (e) {
        catalog[provider].error = failureText(e)
        // 另一平台仍可使用时页面照常显示，需要单独告知缺少的平台。
        if (!disposed) push(providerName(provider) + ' ' + t('quality.optionsFailed'), 'danger')
      }
      finally { delete opening[provider] }
    })()
  }
  const current = computed(() => catalog[s.provider]), spec = computed(() => current.value.models.find(m => m.model === s.model))
  const supports = (model: Model | undefined, id: string) => !!model && !model.unsupported.includes(id)
  // 指定的账号失效后，清除路由参数、切模型或重读目录都不能替管理员另选一个账号。
  const needsChoice = ref('')
  function clearSelection(reason = 'quality.selectionGone') {
    needsChoice.value = reason
    s.account = ''; s.picked = []; s.front = []
    reset()
  }
  function reconcile(upstream?: string) {
    const changed = !spec.value || upstream !== spec.value.upstreamModel
    if (!spec.value) s.model = bestModel(s.provider)
    const kept = marked.value.filter(x => x.ok).map(x => x.id)
    if (changed || (selecting.value ? !kept.length : !viewed.value?.ok)) {
      if (!needsChoice.value && s.account) push(t('quality.selectionGone'), 'warning')
      clearSelection()
    } else if (selecting.value && !viewed.value?.ok) {
      s.account = kept[0]!
    }
  }
  watch(() => s.account, (id) => { if (id) needsChoice.value = '' }, { flush: 'sync' })
  watch(() => s.picked, (ids) => {
    if (needsChoice.value && ids.length) s.account = ids[0]!
  }, { flush: 'sync' })
  watch(spec, (value, old) => {
    if (old && (old.upstreamModel !== value?.upstreamModel || (s.project === 'dubias' && old.listed !== value?.listed))) context++
    if (s.effort && value && !value.efforts.includes(s.effort)) s.effort = ''
  }, { flush: 'sync' })
  /** 优先覆盖指定账号，再按全部可用账号数选，避免默认落在账号都无权使用的模型上。 */
  function bestModel(provider: Provider, ids: string[] = []) {
    const { models, accounts } = catalog[provider], count = (model: Model, list: string[]) => list.filter(id => supports(model, id)).length
    const all = accounts.map(a => a.id)
    return [...models].sort((a, b) => count(b, ids) - count(a, ids) || count(b, all) - count(a, all))[0]?.model ?? ''
  }

  // 列表与账号概览共用记录。重叠的检测只有一份，分页淘汰的旧活动记录不会从另一份摘要回填。
  const history = shallowRef<Run[]>([]), loaded = ref(''), feedError = ref('')
  const feed = computed(() => s.provider + '/' + s.project)
  const inFeed = (r: Run) => r.provider === s.provider && r.module === s.project
  const recentReady = ref(false), recentError = ref('')
  const recentKey = computed(() => !selecting.value && s.account ? s.provider + '/' + s.account : '')
  const inRecent = (r: Run) => !!recentKey.value && r.provider === s.provider && r.accountId === s.account
  const visible = (r: Run) => inFeed(r) || inRecent(r)
  let feedRequest: AbortController | undefined, recentRequest: AbortController | undefined
  let openingFeed: Promise<void> | undefined
  // 自定义绘图按提示词分组，列表与账号概览都有可能超过一页。
  async function latest(query: { provider: Provider, module?: Project, accountId?: string }, signal: AbortSignal) {
    const params = { ...query, latest: true, limit: PAGE }
    const first = await quality.history(params, signal), rows = first.items
    for (let offset = PAGE; offset < first.total && !signal.aborted; offset += PAGE) {
      rows.push(...(await quality.history({ ...params, offset }, signal)).items)
    }
    return rows
  }
  // 分页期间到达的新提交和 SSE 终态优先于在途历史响应。已过期或被更新记录替代的旧行随快照淘汰。
  function snapshot(rows: Run[], before: Run[], includes: (r: Run) => boolean) {
    const old = new Set(before), ids = new Set(rows.map(r => r.id))
    history.value = merge(rows, history.value.filter(r => !includes(r) || !old.has(r) || ids.has(r.id)))
  }
  async function readRuns() {
    feedRequest?.abort()
    const { signal } = feedRequest = new AbortController(), key = feed.value, before = history.value, poll = tray.checks.value
    try {
      const rows = await latest({ provider: s.provider, module: s.project }, signal)
      if (signal.aborted || key !== feed.value) return
      snapshot(rows, before, inFeed)
      loaded.value = key
      feedError.value = ''
    } catch (e) { if (!signal.aborted) feedError.value = failureText(e) }
    finally {
      if (!signal.aborted) {
        feedRequest = undefined
        if (poll !== tray.checks.value) reconcileActive()
      }
    }
  }
  watch(feed, () => { history.value = history.value.filter(visible); loaded.value = ''; feedError.value = ''; openingFeed = readRuns() }, { immediate: true })

  // 正在查看的账号在各项目的最近结果。换模型时只重新筛选，不重新读取。
  async function readRecent() {
    recentRequest?.abort()
    recentRequest = undefined
    const key = recentKey.value
    if (!key) return
    const { signal } = recentRequest = new AbortController(), before = history.value, poll = tray.checks.value
    try {
      const rows = await latest({ provider: s.provider, accountId: s.account }, signal)
      if (signal.aborted || key !== recentKey.value) return
      snapshot(rows, before, inRecent)
      recentReady.value = true
      recentError.value = ''
    } catch (e) { if (!signal.aborted) { recentReady.value = false; recentError.value = failureText(e) } }
    finally {
      if (!signal.aborted) {
        recentRequest = undefined
        if (poll !== tray.checks.value) reconcileActive()
      }
    }
  }
  watch(recentKey, () => { history.value = history.value.filter(visible); recentReady.value = false; recentError.value = ''; void readRecent() })
  // SSE 已交付整批账号状态。直接合并，避免每个账号启动和结束时分别重查历史与托盘。
  function progress(updates: Run[]) {
    const rows = updates.filter(visible)
    if (rows.length) history.value = merge(history.value, rows)
  }
  // 快速结束的任务可能一次也没出现在托盘。成功轮询后同时检查本地活动摘要与托盘移除的行。
  // 分页中只记下缺失编号，等页面读完再核对终态；每个视图至多补读一次。
  const disappeared = new Map<string, Run>()
  function reconcileActive() {
    const known = new Set(tray.checks.value.map(r => r.id))
    for (const r of history.value) if (!isActive(r)) known.add(r.id)
    let list = false, account = false
    for (const r of [...disappeared.values(), ...history.value]) {
      if (isActive(r) && !known.has(r.id)) {
        if (inFeed(r)) {
          if (feedRequest) continue
          list = true
        } else if (inRecent(r)) {
          if (recentRequest) continue
          account = true
        }
      }
      disappeared.delete(r.id)
    }
    if (list) void readRuns()
    if (account) void readRecent()
  }
  watch(tray.checks, (now, old) => {
    const ids = new Set(now.map(r => r.id))
    for (const r of old) if (!ids.has(r.id) && visible(r)) disappeared.set(r.id, r)
    reconcileActive()
  })

  const prompt = computed(() => (s.topic === 'custom' ? s.custom : presetOf(s.topic)).trim())
  /** 合并轮询到的进度。已读到终态的检测不会被较旧的进度覆盖。 */
  function merge(rows: Run[], updates: Run[]) {
    const map = new Map(rows.map(r => [r.id, r]))
    for (const r of updates) {
      const old = map.get(r.id)
      if (old && isActive(r) && (!isActive(old) || old.completed > r.completed || (old.status === 'running' && r.status === 'queued'))) continue
      map.set(r.id, r)
    }
    return [...map.values()].sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt) || b.id.localeCompare(a.id))
  }
  const known = computed(() => merge(history.value.filter(inFeed), tray.checks.value.filter(inFeed)))
  // 绘图作品只有提示词相同才能比较，换题后只显示该题的结果。
  const matches = (r: Run) => r.provider === s.provider && r.module === s.project && r.model === s.model
    && r.upstreamModel === spec.value?.upstreamModel && (r.module !== 'drawing' || r.prompt === prompt.value)
  const lastKnown = computed(() => !selecting.value && !s.fresh.includes(s.project) && s.account
    ? known.value.find(r => r.accountId === s.account && matches(r)) : undefined)
  const check = useCheck(() => lastKnown.value && { task: lastKnown.value.taskId, run: lastKnown.value.id }, progress)
  // 正在查看的检测有实时进度，且只有它带有完整的指纹排名。
  const all = computed(() => { const live = check.run.value; return live && known.value.some(r => r.id === live.id) ? merge(known.value, [live]) : known.value })
  const byAccount = computed(() => {
    const map = new Map<string, Run>()
    for (const r of all.value) if (matches(r) && !map.has(r.accountId)) map.set(r.accountId, r)
    return map
  })
  const last = computed(() => selecting.value ? undefined : byAccount.value.get(s.account))
  const rows = computed(() => current.value.accounts.map((account) => {
    const run = byAccount.value.get(account.id), result = run && summaryOf(run)
    // 只有当前项目正在检测时才不能再选，其他项目可以继续提交，由后端为同一账号排队。
    return { id: account.id, name: shortName(account), email: account.email?.trim() ?? '', run, result, ok: supports(spec.value, account.id), busy: !!run && isActive(run), alert: !!result && ATTENTION.includes(result.verdict) }
  }).sort((a, b) => Number(b.ok) - Number(a.ok) || Number(s.front.includes(b.id)) - Number(s.front.includes(a.id))))
  /** 绘图取最近一幅，不限当前题目，点击时再切到那道题。run 为空且 ready 为真才是未检测。 */
  const overview = computed(() => {
    const own = (r: Run) => r.provider === s.provider && r.accountId === s.account && r.model === s.model && r.upstreamModel === spec.value?.upstreamModel
    const list = merge(merge(history.value.filter(inRecent), tray.checks.value), all.value).filter(own)
    return PROJECTS.map((p) => { const run = list.find(r => r.module === p.key); return { key: p.key, name: t(p.name), run, result: run && summaryOf(run) } })
  })
  const viewed = computed(() => rows.value.find(x => x.id === s.account))
  const marked = computed(() => rows.value.filter(x => s.picked.includes(x.id)))
  const chosen = computed(() => marked.value.filter(x => x.ok && !x.busy))
  const targets = computed(() => selecting.value ? chosen.value : rows.value.filter(x => x.id === s.account && x.ok && !x.busy))
  const starting = ref(false), pending = ref(sessionStorage.getItem(PENDING_QUALITY_CHECK) ?? ''), resolving = ref(false)

  // 题目
  const drafts = reactive<Partial<Record<Project, Prepared>>>({}), draftError = ref('')
  const settled = computed(() => current.value.ready && !!s.model && loaded.value === feed.value)
  const shownRun = computed(() => s.fresh.includes(s.project) ? undefined : last.value)
  // 切换题量、历史来源时不能短暂显示旧题，也不能用旧编号提交。
  const prepared = computed(() => {
    const own = drafts[s.project]
    if (!own || shownRun.value || (own.from ?? '') !== s.reused) return
    if (s.project === 'ccfingerprint' && own.draft.level !== s.level) return
    return own
  })
  const carried = shallowRef<{ task: string, questions: Question[] }>()
  const sheet = computed<Sheet>(() => {
    const project = s.project, run = shownRun.value, task = check.task.value
    if (!run) {
      const questions = prepared.value?.draft.questions ?? (project === 'drawing' ? [{ module: project, id: 'drawing', prompt: prompt.value, system: '', rule: formatOf(prompt.value), expected: '', count: null, difficulty: null }] : [])
      return { project, questions, items: {} }
    }
    // 同一批账号题目相同，切换账号时先显示题目，回答随后到达。
    const questions = task?.plan.submissionId === run.taskId ? task.plan.questions : carried.value?.task === run.taskId ? carried.value.questions : []
    return { project, run, questions, items: task?.runId === run.id ? check.items.value : {} }
  })
  const level = computed(() => shownRun.value?.level ?? s.level)
  let wanted = 0
  async function prepare() {
    const project = s.project, now = ++wanted, created = Date.now()
    if (project === 'drawing') return
    const from = s.reused, count = s.level
    draftError.value = ''
    try {
      const draft = from ? await quality.repeat(from) : await quality.preview(project, count)
      if (disposed || now !== wanted || s.project !== project || from !== s.reused || count !== s.level) return
      drafts[project] = { draft, expires: created + DRAFT_TTL, from }
    } catch (e) { if (!disposed && now === wanted && s.project === project) draftError.value = failureText(e) }
  }
  // 没有结果或已更换题目时，需要先有一套可以显示的新题目。
  const missing = computed(() => {
    if (!settled.value || s.project === 'drawing' || shownRun.value || prepared.value) return ''
    if (selecting.value ? !chosen.value.length : !viewed.value?.ok) return ''
    return s.project + '/' + s.level + '/' + s.reused
  })
  watch(missing, (value) => { if (value) void prepare() })

  // 只按当前项目和模型的有效账号提交。切换时等新目录和进度就绪，再剔除无权或正在检测的账号。
  watch([settled, starting, chosen], ([ready, submitting, valid]) => {
    if (!ready || submitting || !selecting.value || valid.length === s.picked.length) return
    const lost = s.picked.length - valid.length
    if (valid.length) s.picked = valid.map(x => x.id)
    else clearSelection('quality.noneUsable')
    push(t('quality.removed', { n: lost }), 'warning')
  })
  const attention = computed(() => rows.value.filter(x => x.ok && !x.busy && x.alert))
  const each = computed(() => sheet.value.run?.total ?? sheet.value.questions.length)
  const repeats = computed(() => !!shownRun.value)
  const differs = computed(() => (s.project === 'ccfingerprint' || s.project === 'iqbench') && !!last.value && (last.value.effort ?? '') !== s.effort)
  const problem = computed(() => {
    if (pending.value && !starting.value) return t('quality.pendingSubmission')
    if (!settled.value || feedError.value) return feedError.value || t('quality.loading')
    if (needsChoice.value) return t('quality.needAccount')
    if (selecting.value && targets.value.length !== s.picked.length) return t('quality.noneUsable')
    if (s.project === 'drawing' && !prompt.value) return t('quality.needPrompt')
    if (s.project === 'drawing' && (Array.from(prompt.value).length > PROMPT_LIMIT || /[\p{Cc}]/u.test(prompt.value.replace(/[\n\r\t]/g, '')))) return t('quality.invalidPrompt')
    if (targets.value.length > LIMIT) return t('quality.needLess')
    if (!targets.value.length) return marked.value.length ? t('quality.noneUsable') : viewed.value?.busy ? t('quality.accountBusy', { name: viewed.value.name }) : t('quality.needAccount')
    if (!sheet.value.questions.length) return (shownRun.value ? check.error.value : draftError.value) || t('quality.loading')
    return ''
  })

  // 对比
  const works = (id: string) => ({ id, name: rows.value.find(x => x.id === id)?.name ?? id, run: byAccount.value.get(id) })
  const versus = computed(() => s.versus.map(works))
  // 当前账号排在最前。换题后没测过新题的已选账号仍列出，否则无法取消。
  const candidates = computed(() => rows.value.filter(x => x.ok && (x.run || s.versus.includes(x.id))).map(x => works(x.id)).sort((a, b) => Number(b.id === s.account) - Number(a.id === s.account)))
  const comparing = computed(() => !selecting.value && s.project === 'drawing' && s.compare)
  const others = computed(() => !selecting.value && candidates.value.some(x => x.id !== s.account && x.run))
  function leave() { s.compare = false; s.versus = [] }
  /** 打开选择菜单时，有作品的当前账号默认入选 */
  function preselect() { if (!s.versus.length && last.value) s.versus = [s.account] }
  function toggleVersus(id: string) {
    s.versus = s.versus.includes(id) ? s.versus.filter(x => x !== id) : [...s.versus, id].slice(0, COMPARE_LIMIT)
    // 只剩当前账号时等同于普通查看
    s.compare = s.versus.some(x => x !== s.account)
  }
  // 对比界面只看结果，勾选账号表示准备检测，因此退出对比。
  function pick(ids: string[]) {
    if (ids.length && !selecting.value) {
      if (s.project === 'ccfingerprint') s.level = level.value
      leave()
    }
    s.picked = ids
  }

  // 操作
  function drop() {
    if (s.reused) { wanted++; delete drafts[s.project] }
    s.reused = ''
  }
  watch(prompt, () => { if (s.project === 'drawing' && s.reused) restore() }, { flush: 'sync' })
  function reset() { drop(); s.fresh = []; leave() }
  function view(id: string) { s.account = id; s.picked = []; reset() }
  function enlarge(id: string) { s.account = id; s.compare = false; restore() }
  function go(project: Project) {
    if (project === s.project) return
    wanted++
    if (s.reused) restore()
    s.project = project; draftError.value = ''; leave()
  }
  function restore() { drop(); s.fresh = s.fresh.filter(key => key !== s.project) }
  function draw(topic: Topic) { s.topic = topic; restore() }
  function replacePrompt(text?: string) {
    if (!text || topicOf(text) !== 'custom' || !s.custom.trim() || s.custom.trim() === text) return true
    return confirm({ title: t('quality.replaceTitle'), message: t('quality.replaceMessage'), confirmText: t('quality.replace') })
  }
  async function visit(project: Project, run?: Run) {
    const revision = context, topic = run?.prompt ? topicOf(run.prompt) : undefined
    if (!await replacePrompt(run?.prompt) || disposed || revision !== context) return
    // 确认期间若有新结果，原编号只能在历史中查看，不能把新结果当作所点的记录。
    if (run && overview.value.find(x => x.key === project)?.run?.id !== run.id) return run
    go(project)
    if (topic) { if (topic === 'custom') s.custom = run!.prompt!; leave(); draw(topic) }
    else if (run) restore()
    if (!run) return
    const selected = context
    await nextTick()
    await openingFeed
    if (!disposed && selected === context && shownRun.value?.id !== run.id) return run
  }
  function renew(next: Level = level.value) {
    if (s.project === 'drawing') return
    context++
    const before = missing.value
    if (s.project === 'ccfingerprint') s.level = next
    if (s.reused) restore()
    delete drafts[s.project]
    if (!selecting.value && !s.fresh.includes(s.project)) s.fresh = [...s.fresh, s.project]
    // 上一次出题失败或尚未返回时 missing 不变，监听不会触发，需要直接请求。
    if (missing.value && missing.value === before) void prepare()
  }
  /** 仅在首次打开时默认选一个账号。主动切模型时不得替管理员换号。 */
  function settleAccount() {
    if (needsChoice.value || viewed.value?.ok) return
    s.account = (rows.value.find(x => x.ok && x.run) ?? rows.value.find(x => x.ok))?.id ?? ''
  }
  function choose(provider: Provider, model: string) {
    if (provider !== s.provider) clearSelection('quality.pickProvider')
    s.provider = provider; s.model = model
    if (selecting.value) {
      if (!viewed.value?.ok) s.account = marked.value.find(x => x.ok)?.id ?? ''
    } else if (!needsChoice.value && !viewed.value?.ok) clearSelection()
    else reset()
  }
  const batches = computed(() => {
    const ended = new Set(all.value.filter(r => !isActive(r)).map(r => r.id)), groups = new Map<string, Run[]>()
    for (const r of tray.checks.value) if (isActive(r) && !ended.has(r.id)) groups.set(r.taskId, [...groups.get(r.taskId) ?? [], r])
    return [...groups].map(([id, list]) => {
      const run = list.find(r => r.status === 'running') ?? list[0]!
      const text = list.length > 1 ? t('quality.activeAccounts', { n: list.length })
        : run.status === 'queued' ? t('quality.queued') : `${run.completed}/${run.total}`
      return { id, run, ...batchOf(run), text }
    })
  })
  const stopping = ref<string[]>([])
  watch(() => tray.checks.value, (list) => { stopping.value = stopping.value.filter(id => list.some(r => r.taskId === id)) })
  /** 确认期间轮询可能改变任务顺序和当前账号，只能停止点击时的完整批次编号。 */
  async function stop(run: Run) {
    const task = run.taskId
    if (disposed || stopping.value.includes(task)) return
    const batch = batchOf(run)
    const runs = merge(merge(tray.checks.value, all.value), check.task.value?.runs ?? [])
    const count = runs.filter(r => r.taskId === task && isActive(r)).length
    const accounts = count > 1 ? t('quality.batchAccounts', { name: batch.account, n: count }) : batch.account
    const approved = await confirm({
      title: t('quality.stopBatch', { project: batch.project, id: batch.number }),
      message: t('quality.stopMessage', { model: batch.model, accounts }),
      confirmText: t('quality.stopAll'), danger: true,
    })
    if (!approved || disposed || stopping.value.includes(task)) return
    stopping.value = [...stopping.value, task]
    try { await quality.stop(task) }
    catch (e) {
      stopping.value = stopping.value.filter(id => id !== task)
      // 确认期间检测可能已经自行结束
      if (!(e instanceof ApiError && e.status === 404)) push(failureText(e), 'danger')
    }
    void tray.refresh()
  }

  // 浏览器只记一个尚未确认的提交编号。确认接口等待在途提交，并撤销未消费的预览，不发送模型请求。
  function clearPending(id: string) {
    if (sessionStorage.getItem(PENDING_QUALITY_CHECK) === id) sessionStorage.removeItem(PENDING_QUALITY_CHECK)
    pending.value = ''
  }
  function forgetDraft(id: string) {
    for (const { key } of PROJECTS) if (drafts[key]?.draft.submissionId === id) delete drafts[key]
  }
  function accepted(task: Task) {
    const id = task.plan.submissionId
    clearPending(id)
    forgetDraft(id)
    progress(task.runs)
    void tray.refresh()
  }
  async function recover() {
    const id = pending.value
    if (!id || resolving.value) return
    resolving.value = true
    try {
      const task = await quality.resolve(id)
      if (disposed) return
      if (task) {
        accepted(task)
        push(t('quality.recovered'), 'success')
        return task
      }
      clearPending(id)
      forgetDraft(id)
      push(t('quality.notSubmitted'), 'warning')
    } catch (e) { if (!disposed) push(failureText(e), 'danger') }
    finally { resolving.value = false }
  }
  // 显示中的预览到期后先撤下，再按原题量或显式历史来源重新载入。
  watch([prepared, starting, pending], ([own, submitting, id], _, cleanup) => {
    if (!own || submitting || id === own.draft.submissionId) return
    const timer = setTimeout(() => {
      if (own !== prepared.value || starting.value) return
      delete drafts[s.project]
      push(t('quality.reviewFresh'), 'warning')
    }, Math.max(0, own.expires - Date.now()))
    cleanup(() => clearTimeout(timer))
  })
  // 自动更新可能改变目标的收录情况。只在即将检测时核对当前平台，不轮询模型目录，也不改写历史判定。
  async function checkDubias(before: Model, ids: string[], revision: number) {
    const { models } = await quality.options(s.provider)
    if (disposed || revision !== context || before !== spec.value || !current.value.ready) return false
    const next = models.find(m => m.model === s.model)
    const supported = ids.every(id => supports(next, id))
    const effortGone = s.effort && !next?.efforts.includes(s.effort)
    current.value.models = models
    if (!next || next.upstreamModel !== before.upstreamModel || !supported) {
      reconcile(before.upstreamModel)
      return false
    }
    if (effortGone || next.listed !== before.listed) {
      push(t(effortGone ? 'quality.optionsChanged' : 'quality.listingChanged'), 'warning')
      return false
    }
    return true
  }
  async function start() {
    if (problem.value || starting.value || !spec.value) return
    starting.value = true
    const revision = context, project = s.project, run = shownRun.value, own = prepared.value
    const ids = targets.value.map(x => x.id)
    const selection = { provider: s.provider, model: s.model, upstreamModel: spec.value.upstreamModel, effort: s.effort || null, accountIds: ids, parallel: project === 'drawing' ? 1 : s.parallel }
    const text = prompt.value
    try {
      localStorage.setItem(REMEMBER, String(s.parallel))
      if (project === 'dubias' && !await checkDubias(spec.value, ids, revision)) return
      let draft = own?.draft
      if (run) draft = await quality.repeat(run.taskId)
      else if (project === 'drawing' && !draft) draft = s.reused ? await quality.repeat(s.reused) : await quality.drawing(text, formatOf(text))
      else if (own && Date.now() >= own.expires) {
        forgetDraft(own.draft.submissionId)
        push(t('quality.reviewFresh'), 'warning')
        return
      }
      if (!draft || revision !== context || problem.value || shownRun.value?.id !== run?.id || JSON.stringify(targets.value.map(x => x.id)) !== JSON.stringify(ids)) return
      if (project === 'drawing' && (draft.questions[0]?.prompt !== text || draft.questions[0]?.rule !== sheet.value.questions[0]?.rule)) { push(t('quality.changedPrompt'), 'warning'); return }
      const id = draft.submissionId
      sessionStorage.setItem(PENDING_QUALITY_CHECK, id)
      pending.value = id
      let task: Task | undefined
      try {
        task = await quality.submit({ ...selection, submissionId: id })
        if (disposed) return
        accepted(task)
      } catch (e) {
        if (disposed) return
        if (e instanceof ApiError && e.status >= 400 && e.status < 500 && e.status !== 408) {
          clearPending(id)
          if (e.status === 409) forgetDraft(id)
          if (e.status === 400 || e.status === 409) void refreshCatalogs()
          throw e
        }
        task = await recover()
      }
      // 迟到的确认只更新原批次，保留管理员在此期间所做的新选择。
      if (!task || revision !== context) return
      carried.value = { task: id, questions: task.plan.questions }
      reset()
      s.front = [...ids, ...rows.value.filter(x => x.busy && !ids.includes(x.id)).map(x => x.id)]
      if (project === 'drawing' && ids.length > 1) { s.versus = ids.slice(0, COMPARE_LIMIT); s.compare = true }
      if (!ids.includes(s.account)) s.account = ids[0]!
      s.picked = []
    } catch (e) {
      if (!disposed) push(failureText(e), 'danger')
    } finally { starting.value = false }
  }

  /** 托盘链接可能指向已结束的检测，不能因为切换账号或请求晚到而回到另一条记录。 */
  async function linkedTask(task: string, id?: string) {
    const view = ++openingView, revision = context
    try {
      const { runs } = await quality.detail(task, id)
      if (view !== openingView || revision !== context) return
      const found = id ? runs.find(r => r.id === id) : runs[0]
      if (!found) push(t('quality.noMatch'), 'warning')
      return found
    } catch (e) {
      if (view === openingView && revision === context) push(failureText(e), 'danger')
    }
  }
  /** 先校验当前目录、覆盖确认及原题版本。失败或取消时保留原来的勾选、题目和提示词。 */
  async function adopt(run: Run, reuse?: () => boolean) {
    const provider = run.provider as Provider, view = ++openingView, revision = context
    const stale = () => disposed || view !== openingView || revision !== context || (reuse && !reuse())
    try {
      const own = await readCatalog(provider)
      if (stale()) return
      const model = own.models.find(m => m.model === run.model && m.upstreamModel === run.upstreamModel)
      if (!model) { push(t('quality.modelGone', { model: run.model }), 'warning'); return false }
      if (!own.accounts.some(a => a.id === run.accountId) || !supports(model, run.accountId)) { push(t('quality.accountGone', { name: accountName(run) }), 'warning'); return false }
      if (reuse && run.effort && !model.efforts.includes(run.effort)) { push(t('quality.effortGone'), 'warning'); return false }
      if (!await replacePrompt(run.prompt) || stale()) return
      const created = Date.now(), draft = reuse ? await quality.repeat(run.taskId) : undefined
      if (stale()) return
      s.picked = []
      catalog[provider] = own
      s.provider = provider; s.model = run.model; s.account = run.accountId
      reset(); go(run.module)
      if (run.prompt) { s.topic = topicOf(run.prompt); if (s.topic === 'custom') s.custom = run.prompt }
      if (draft) {
        wanted++
        draftError.value = ''
        s.effort = run.effort ?? ''
        if (run.module === 'ccfingerprint') s.level = run.level
        if (run.module !== 'drawing' && PARALLEL.includes(run.parallel)) s.parallel = run.parallel
        s.fresh = [run.module]; s.reused = run.taskId
        drafts[run.module] = { draft, expires: created + DRAFT_TTL, from: run.taskId }
      }
      return true
    } catch (e) {
      if (stale()) return
      push(failureText(e), 'danger')
      return false
    }
  }
  /** 账号管理带入的账号：一个直接查看，多个则勾选。 */
  async function select(provider: Provider, ids: string[]) {
    clearSelection()
    if (s.provider !== provider) { s.provider = provider; s.model = '' }
    const view = ++openingView, revision = context
    await openCatalog(provider)
    const own = catalog[provider]
    if (disposed || !own.ready || view !== openingView || revision !== context) return
    const existing = ids.filter(id => own.accounts.some(a => a.id === id))
    if (!existing.length || !existing.every(id => supports(spec.value, id))) s.model = bestModel(provider, existing)
    const usable = existing.filter(id => supports(spec.value, id))
    if (!usable.length) { push(t('quality.selectionGone'), 'warning'); return }
    if (usable.length < ids.length) push(t('quality.accountsGone'), 'warning')
    s.account = usable[0]!
    s.picked = ids.length > 1 ? usable : []
    s.front = s.picked
  }

  /** 首次打开沿用最近一次检测的模型和账号，没有记录时选可用账号最多的模型。 */
  async function begin() {
    const project = s.project, view = openingView
    await Promise.all(providers.map(openCatalog))
    if (disposed || s.model || view !== openingView) return
    if (needsChoice.value) { s.model = bestModel(s.provider); return }
    const page = await quality.history({ module: project, limit: 20 }).catch(() => undefined)
    // 等待期间可能已由链接指定了账号
    if (disposed || s.model || needsChoice.value || view !== openingView) return
    // 较新的记录可能属于已移除或已停用的账号，取第一条仍可使用的。
    const recent = page?.items.find((r) => {
      const own = catalog[r.provider as Provider]
      return project === s.project && own?.accounts.some(a => a.id === r.accountId) && supports(own.models.find(m => m.model === r.model && m.upstreamModel === r.upstreamModel), r.accountId)
    })
    if (recent) {
      s.provider = recent.provider as Provider; s.model = recent.model; s.account = recent.accountId
      s.effort = recent.effort && spec.value?.efforts.includes(recent.effort) ? recent.effort : ''
    } else {
      s.provider = providers.find(p => catalog[p].accounts.length && catalog[p].models.length) ?? providers[0]!
      s.model = bestModel(s.provider)
    }
    settleAccount()
  }
  async function refreshCatalogs() {
    await Promise.all(Object.values(opening))
    if (disposed) return
    for (const p of providers) catalog[p].ready = false
    await Promise.all(providers.map(openCatalog))
  }
  async function reload() {
    draftError.value = ''
    if (check.error.value) void check.load()
    await Promise.all([refreshCatalogs(), readRuns(), readRecent()])
    if (!disposed && current.value.ready && !s.model) await begin()
  }
  /** 无法开始任何检测的原因，此时右侧不显示题目 */
  const blocked = computed(() => {
    const own = current.value
    if (own.error) return { title: t('quality.optionsFailed'), hint: own.error }
    if (!own.ready) return undefined
    if (!own.accounts.length) return { title: t('quality.noEligible'), hint: t('quality.noEligibleHint') }
    if (!own.models.length) return { title: t('quality.noTextModel'), hint: t('quality.noTextModelHint') }
    if (s.model && !rows.value.some(x => x.ok)) return { title: t('quality.noSupport'), hint: t('quality.noSupportHint') }
    if (needsChoice.value) return { title: t('quality.needAccount'), hint: t(needsChoice.value) }
    return undefined
  })
  const error = computed(() => feedError.value || (shownRun.value ? check.error.value : draftError.value))

  return reactive({
    s, catalog, providers, spec, rows, overview, recentReady, recentError, viewed, last, sheet, level, prompt, marked, chosen, targets, attention, each, repeats, differs, problem, blocked, error, settled,
    reconnecting: check.reconnecting, versus, candidates, comparing, others, batches, starting, stopping, selecting, pick,
    leave, preselect, toggleVersus, enlarge, view, go, visit, readRecent, draw, renew, restore, choose, start, stop, linkedTask, adopt, select, begin, reload,
    pending, resolving, recover, refreshCatalogs,
  })
}
export type Bench = ReturnType<typeof useBench>
