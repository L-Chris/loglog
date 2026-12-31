import { DAY, HOUR, resolveRange } from "../types"
import type { Filters, Level, TimeRange } from "../types"
import { fromDatetimeLocal, toDatetimeLocal } from "../format"

const PRESETS: Array<{ ms: number; label: string }> = [
  { ms: HOUR, label: "最近 1 小时" },
  { ms: 6 * HOUR, label: "最近 6 小时" },
  { ms: DAY, label: "最近 24 小时" },
  { ms: 3 * DAY, label: "最近 3 天" },
  { ms: 7 * DAY, label: "最近 7 天" },
]

const LEVELS: Array<{ value: Level | ""; label: string }> = [
  { value: "", label: "全部级别" },
  { value: "debug", label: "DEBUG" },
  { value: "info", label: "INFO" },
  { value: "warn", label: "WARN" },
  { value: "error", label: "ERROR" },
]

interface Props {
  draft: Filters
  onChange: (next: Filters) => void
  onApply: () => void
  onReset: () => void
  busy: boolean
}

export function FilterBar({ draft, onChange, onApply, onReset, busy }: Props) {
  const set = (patch: Partial<Filters>) => onChange({ ...draft, ...patch })

  const rangeValue =
    draft.range.kind === "preset" ? String(draft.range.ms) : "custom"

  const onRangeChange = (value: string) => {
    let range: TimeRange
    if (value === "custom") {
      const resolved = resolveRange(draft.range, Date.now())
      range = { kind: "custom", from: resolved.from, to: resolved.to }
    } else {
      range = { kind: "preset", ms: Number(value) }
    }
    set({ range })
  }

  const customFrom =
    draft.range.kind === "custom" ? toDatetimeLocal(draft.range.from) : ""
  const customTo =
    draft.range.kind === "custom" ? toDatetimeLocal(draft.range.to) : ""

  return (
    <form
      className="filters"
      onSubmit={(e) => {
        e.preventDefault()
        onApply()
      }}
      aria-label="日志筛选"
    >
      <div className="filter-row">
        <label className="field">
          <span className="field-label">接收时间</span>
          <select
            value={rangeValue}
            onChange={(e) => onRangeChange(e.target.value)}
            aria-label="时间范围"
          >
            {PRESETS.map((p) => (
              <option key={p.ms} value={String(p.ms)}>
                {p.label}
              </option>
            ))}
            <option value="custom">自定义区间</option>
          </select>
        </label>
        {draft.range.kind === "custom" && (
          <>
            <label className="field">
              <span className="field-label">起(本地)</span>
              <input
                type="datetime-local"
                step={1}
                value={customFrom}
                aria-label="起始时间"
                onChange={(e) => {
                  const ms = fromDatetimeLocal(e.target.value)
                  if (ms !== null && draft.range.kind === "custom")
                    set({ range: { ...draft.range, from: ms } })
                }}
              />
            </label>
            <label className="field">
              <span className="field-label">止(本地)</span>
              <input
                type="datetime-local"
                step={1}
                value={customTo}
                aria-label="结束时间"
                onChange={(e) => {
                  const ms = fromDatetimeLocal(e.target.value)
                  if (ms !== null && draft.range.kind === "custom")
                    set({ range: { ...draft.range, to: ms } })
                }}
              />
            </label>
          </>
        )}
        <label className="field">
          <span className="field-label">级别</span>
          <select
            value={draft.level}
            onChange={(e) => set({ level: e.target.value as Level | "" })}
            aria-label="级别"
          >
            {LEVELS.map((l) => (
              <option key={l.value} value={l.value}>
                {l.label}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span className="field-label">环境</span>
          <input
            type="text"
            value={draft.environment}
            placeholder="全部环境"
            list="env-suggestions"
            onChange={(e) => set({ environment: e.target.value })}
            aria-label="环境"
          />
          <datalist id="env-suggestions">
            <option value="production" />
            <option value="staging" />
            <option value="development" />
          </datalist>
        </label>
      </div>
      <div className="filter-row">
        <label className="field">
          <span className="field-label">用户 ID</span>
          <input
            type="text"
            value={draft.user_id}
            placeholder="如 u_42"
            onChange={(e) => set({ user_id: e.target.value })}
            aria-label="用户 ID"
          />
        </label>
        <label className="field">
          <span className="field-label">会话 ID</span>
          <input
            type="text"
            value={draft.session_id}
            placeholder="如 s_71"
            onChange={(e) => set({ session_id: e.target.value })}
            aria-label="会话 ID"
          />
        </label>
        <label className="field field-grow">
          <span className="field-label">消息关键词</span>
          <input
            type="text"
            value={draft.q}
            placeholder="消息子串匹配,如 保存"
            onChange={(e) => set({ q: e.target.value })}
            aria-label="消息关键词"
          />
        </label>
        <div className="filter-actions">
          <button type="submit" className="btn btn-primary" disabled={busy}>
            查询
          </button>
          <button type="button" className="btn" onClick={onReset} disabled={busy}>
            重置
          </button>
        </div>
      </div>
    </form>
  )
}