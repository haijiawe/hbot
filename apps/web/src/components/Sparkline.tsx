export function Sparkline({
  data,
  width = 116,
  height = 44,
  color = 'var(--accent)',
  id,
}: {
  data: number[]
  width?: number
  height?: number
  color?: string
  id: string
}) {
  if (!data.length) return null
  const max = Math.max(...data)
  const min = Math.min(...data)
  const span = max - min || 1
  const stepX = width / (data.length - 1)
  const y = (v: number) => height - 4 - ((v - min) / span) * (height - 10)

  const line = data.map((v, i) => `${i === 0 ? 'M' : 'L'}${(i * stepX).toFixed(1)},${y(v).toFixed(1)}`).join(' ')
  const area = `${line} L${width},${height} L0,${height} Z`

  return (
    <svg viewBox={`0 0 ${width} ${height}`} className="spark" aria-hidden="true">
      <path d={area} fill={color} opacity="0.07" />
      <path d={line} fill="none" stroke={color} strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" />
      <circle cx={width - 1} cy={y(data[data.length - 1])} r="2.4" fill={color} />
      <title>{`spark-${id}`}</title>
    </svg>
  )
}

export function AreaChart({
  series,
  secondary,
  height = 150,
  secondaryColor = 'var(--ok)',
}: {
  series: number[]
  secondary?: number[]
  height?: number
  secondaryColor?: string
}) {
  const width = 640
  const all = secondary ? [...series, ...secondary] : series
  const max = Math.max(...all) * 1.12
  const stepX = width / Math.max(1, series.length - 1)
  const y = (v: number) => height - 18 - (v / max) * (height - 34)
  const pathOf = (data: number[]) =>
    data.map((v, i) => `${i === 0 ? 'M' : 'L'}${(i * stepX).toFixed(1)},${y(v).toFixed(1)}`).join(' ')
  const line = pathOf(series)
  const secondLine = secondary ? pathOf(secondary) : ''
  const area = `${line} L${width},${height - 18} L0,${height - 18} Z`

  return (
    <svg viewBox={`0 0 ${width} ${height}`} style={{ width: '100%', height }} aria-hidden="true">
      {[0.25, 0.5, 0.75].map((p) => (
        <line
          key={p}
          x1="0"
          x2={width}
          y1={18 + (height - 34) * p}
          y2={18 + (height - 34) * p}
          stroke="var(--line)"
          strokeDasharray="2 4"
        />
      ))}
      <path d={area} fill="var(--accent)" opacity="0.06" />
      <path d={line} fill="none" stroke="var(--accent)" strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" />
      {secondary && <path d={secondLine} fill="none" stroke={secondaryColor} strokeWidth="1.8" strokeDasharray="4 4" strokeLinejoin="round" strokeLinecap="round" />}
      {series.map((v, i) =>
        i % 6 === 0 ? (
          <circle key={i} cx={i * stepX} cy={y(v)} r="2.2" fill="var(--surface)" stroke="var(--accent)" strokeWidth="1.6" />
        ) : null,
      )}
    </svg>
  )
}
