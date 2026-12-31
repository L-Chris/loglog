/** 品牌图形:三条错落的日志行,末尾一枚错误红点。 */
export function BrandMark({ size = 26 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      aria-hidden="true"
      className="brand-mark"
    >
      <rect width="24" height="24" rx="6" fill="var(--accent)" />
      <rect x="5" y="6" width="11" height="2.4" rx="1.2" fill="#fff" opacity=".92" />
      <rect x="5" y="10.8" width="14" height="2.4" rx="1.2" fill="#fff" />
      <rect x="5" y="15.6" width="8" height="2.4" rx="1.2" fill="#fff" opacity=".75" />
      <circle cx="17.6" cy="16.8" r="2" fill="#f87171" />
    </svg>
  )
}