interface Props {
  page: number
  count: number
  hasPrev: boolean
  hasNext: boolean
  loading: boolean
  onPrev: () => void
  onNext: () => void
}

export function Pagination({
  page,
  count,
  hasPrev,
  hasNext,
  loading,
  onPrev,
  onNext,
}: Props) {
  return (
    <div className="pager">
      <span className="pager-info" aria-live="polite">
        第 {page} 页 · 本页 {count} 条
      </span>
      <div className="pager-btns">
        <button
          type="button"
          className="btn"
          onClick={onPrev}
          disabled={!hasPrev || loading}
        >
          上一页
        </button>
        <button
          type="button"
          className="btn"
          onClick={onNext}
          disabled={!hasNext || loading}
        >
          下一页
        </button>
      </div>
    </div>
  )
}