import { useCallback, useEffect, useRef, useState } from "react"
import { fetchLogs, fetchProjects } from "./api"
import type { Filters, LogItem, LogsPage, Project } from "./types"
import { defaultFilters, resolveRange } from "./types"
import { formatClock } from "./format"
import { BrandMark } from "./components/BrandMark"
import { FilterBar } from "./components/FilterBar"
import { LogTable } from "./components/LogTable"
import { DetailDrawer } from "./components/DetailDrawer"
import { Pagination } from "./components/Pagination"
import { EmptyState, ErrorState, SkeletonTable, Spinner } from "./components/States"

interface Pager {
  /** stack[i] 为第 i+1 页的请求游标,首页为 null。 */
  stack: Array<string | null>
  index: number
}

const INITIAL_PAGER: Pager = { stack: [null], index: 0 }

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : "发生未知错误"
}

export default function App() {
  const [projects, setProjects] = useState<Project[] | null>(null)
  const [projectsError, setProjectsError] = useState<string | null>(null)
  const [projectsTick, setProjectsTick] = useState(0)
  const [projectId, setProjectId] = useState("")

  const [draft, setDraft] = useState<Filters>(defaultFilters)
  const [applied, setApplied] = useState<Filters>(defaultFilters)
  const [pager, setPager] = useState<Pager>(INITIAL_PAGER)

  const [data, setData] = useState<LogsPage | null>(null)
  const [logsLoading, setLogsLoading] = useState(false)
  const [logsError, setLogsError] = useState<string | null>(null)
  const [updatedAt, setUpdatedAt] = useState<number | null>(null)
  const [refreshTick, setRefreshTick] = useState(0)
  const [selected, setSelected] = useState<LogItem | null>(null)
  const requestSeq = useRef(0)

  useEffect(() => {
    const ctrl = new AbortController()
    setProjectsError(null)
    fetchProjects(ctrl.signal)
      .then((list) => {
        setProjects(list)
        setProjectId((current) => current || (list[0]?.id ?? ""))
      })
      .catch((err) => {
        if (ctrl.signal.aborted) return
        setProjectsError(errorMessage(err))
      })
    return () => ctrl.abort()
  }, [projectsTick])

  useEffect(() => {
    if (!projectId) return
    const ctrl = new AbortController()
    const seq = ++requestSeq.current
    setLogsLoading(true)
    setLogsError(null)
    const { from, to } = resolveRange(applied.range, Date.now())
    fetchLogs(
      {
        project_id: projectId,
        environment: applied.environment,
        from,
        to,
        level: applied.level,
        user_id: applied.user_id,
        session_id: applied.session_id,
        q: applied.q,
        cursor: pager.stack[pager.index],
      },
      ctrl.signal,
    )
      .then((pageData) => {
        if (seq !== requestSeq.current) return
        setData(pageData)
        setUpdatedAt(Date.now())
        setLogsLoading(false)
      })
      .catch((err) => {
        if (ctrl.signal.aborted || seq !== requestSeq.current) return
        setLogsError(errorMessage(err))
        setLogsLoading(false)
      })
    return () => ctrl.abort()
  }, [projectId, applied, pager, refreshTick])

  const applyFilters = useCallback((next: Filters) => {
    setDraft(next)
    setApplied(next)
    setPager(INITIAL_PAGER)
    setSelected(null)
  }, [])

  const resetFilters = useCallback(() => {
    applyFilters(defaultFilters())
  }, [applyFilters])

  const changeProject = (id: string) => {
    setProjectId(id)
    setPager(INITIAL_PAGER)
    setSelected(null)
    setData(null)
  }

  /** 查看会话:保留项目、环境和时间范围,清除其他过滤条件。 */
  const viewSession = useCallback(
    (item: LogItem) => {
      if (!item.session_id) return
      applyFilters({
        ...applied,
        level: "",
        user_id: "",
        q: "",
        session_id: item.session_id,
      })
    },
    [applied, applyFilters],
  )

  const exitSession = () => applyFilters({ ...applied, session_id: "" })

  const refresh = () => setRefreshTick((t) => t + 1)

  if (projectsError) {
    return (
      <Shell>
        <ErrorState
          message={projectsError}
          onRetry={() => setProjectsTick((t) => t + 1)}
        />
      </Shell>
    )
  }
  if (!projects) {
    return (
      <Shell>
        <Spinner label="正在加载项目…" />
      </Shell>
    )
  }
  if (projects.length === 0) {
    return (
      <Shell>
        <EmptyState hasFilters={false} />
        <p className="state-hint center">
          尚未配置任何项目。项目由部署配置维护,请先在服务端添加项目。
        </p>
      </Shell>
    )
  }

  const hasFilters = Boolean(
    applied.level ||
      applied.user_id ||
      applied.session_id ||
      applied.q ||
      applied.environment,
  )

  return (
    <Shell
      projects={projects}
      projectId={projectId}
      onProjectChange={changeProject}
      updatedAt={updatedAt}
      onRefresh={refresh}
      refreshing={logsLoading}
    >
      <FilterBar
        draft={draft}
        onChange={setDraft}
        onApply={() => applyFilters(draft)}
        onReset={resetFilters}
        busy={logsLoading}
      />
      {applied.session_id && (
        <div className="session-banner" role="status">
          <span className="session-label">正在查看会话</span>
          <code>{applied.session_id}</code>
          <button type="button" className="link-btn" onClick={exitSession}>
            退出会话视图
          </button>
        </div>
      )}
      <main className="content">
        {logsError ? (
          <ErrorState message={logsError} onRetry={refresh} />
        ) : !data ? (
          <SkeletonTable />
        ) : data.items.length === 0 ? (
          <EmptyState hasFilters={hasFilters} />
        ) : (
          <LogTable
            items={data.items}
            selectedId={selected?.event_id ?? null}
            loading={logsLoading}
            onSelect={setSelected}
          />
        )}
      </main>
      <Pagination
        page={pager.index + 1}
        count={data?.items.length ?? 0}
        hasPrev={pager.index > 0}
        hasNext={Boolean(data?.next_cursor)}
        loading={logsLoading || Boolean(logsError)}
        onPrev={() =>
          setPager((p) => ({ ...p, index: Math.max(0, p.index - 1) }))
        }
        onNext={() => {
          if (!data?.next_cursor) return
          setPager((p) => ({
            stack: [...p.stack.slice(0, p.index + 1), data.next_cursor],
            index: p.index + 1,
          }))
        }}
      />
      {selected && (
        <DetailDrawer
          item={selected}
          onClose={() => setSelected(null)}
          onViewSession={viewSession}
        />
      )}
    </Shell>
  )
}

function Shell({
  children,
  projects,
  projectId,
  onProjectChange,
  updatedAt,
  onRefresh,
  refreshing,
}: {
  children: React.ReactNode
  projects?: Project[]
  projectId?: string
  onProjectChange?: (id: string) => void
  updatedAt?: number | null
  onRefresh?: () => void
  refreshing?: boolean
}) {
  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <BrandMark />
          <span className="brand-name">Loglog</span>
          <span className="brand-sub">日志控制台</span>
        </div>
        {projects && (
          <div className="topbar-controls">
            <label className="project-picker">
              <span className="field-label">项目</span>
              <select
                value={projectId}
                onChange={(e) => onProjectChange?.(e.target.value)}
                aria-label="项目"
              >
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </label>
            <span className="updated-at" aria-live="polite">
              {updatedAt ? `更新于 ${formatClock(updatedAt)}` : ""}
            </span>
            <button
              type="button"
              className="btn"
              onClick={onRefresh}
              disabled={refreshing}
            >
              刷新
            </button>
          </div>
        )}
      </header>
      {children}
    </div>
  )
}