export function Spinner({ label }: { label: string }) {
  return (
    <div className="state-block" role="status">
      <span className="spinner" aria-hidden="true" />
      <p className="state-title">{label}</p>
    </div>
  )
}

export function ErrorState({
  message,
  onRetry,
}: {
  message: string
  onRetry: () => void
}) {
  return (
    <div className="state-block" role="alert">
      <svg width="28" height="28" viewBox="0 0 24 24" aria-hidden="true" className="state-icon state-icon-error">
        <circle cx="12" cy="12" r="10" fill="none" stroke="currentColor" strokeWidth="1.6" />
        <path d="M12 7v6" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
        <circle cx="12" cy="16.4" r="1.1" fill="currentColor" />
      </svg>
      <p className="state-title">加载失败</p>
      <p className="state-hint">{message}</p>
      <button type="button" className="btn" onClick={onRetry}>
        重试
      </button>
    </div>
  )
}

export function EmptyState({ hasFilters }: { hasFilters: boolean }) {
  return (
    <div className="state-block">
      <svg width="28" height="28" viewBox="0 0 24 24" aria-hidden="true" className="state-icon">
        <rect x="4" y="5" width="16" height="14" rx="2.5" fill="none" stroke="currentColor" strokeWidth="1.6" />
        <path d="M8 10h8M8 14h5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
      </svg>
      <p className="state-title">当前条件下没有日志</p>
      <p className="state-hint">
        {hasFilters
          ? "尝试放宽时间范围、清除部分筛选,或确认客户端已成功上报"
          : "尝试扩大时间范围,或确认客户端已成功上报"}
      </p>
    </div>
  )
}

export function SkeletonTable() {
  return (
    <div className="table-wrap" aria-busy="true" role="status" aria-label="正在加载日志">
      <table className="log-table">
        <thead>
          <tr>
            <th className="col-time">接收时间</th>
            <th className="col-level">级别</th>
            <th className="col-message">消息</th>
            <th className="col-user">用户</th>
            <th className="col-platform">平台</th>
            <th className="col-release">版本</th>
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: 8 }, (_, i) => (
            <tr key={i} className="skeleton-row">
              <td className="col-time"><span className="skeleton" style={{ width: "13ch" }} /></td>
              <td className="col-level"><span className="skeleton" style={{ width: "5ch" }} /></td>
              <td className="col-message"><span className="skeleton" style={{ width: `${55 - (i % 4) * 9}%` }} /></td>
              <td className="col-user"><span className="skeleton" style={{ width: "6ch" }} /></td>
              <td className="col-platform"><span className="skeleton" style={{ width: "4ch" }} /></td>
              <td className="col-release"><span className="skeleton" style={{ width: "6ch" }} /></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}