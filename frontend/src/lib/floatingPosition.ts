/** Top-left of a floating window kept fully inside an area of `areaW` x `areaH`. */
export function clampPosition(
  left: number,
  top: number,
  boxW: number,
  boxH: number,
  areaW: number,
  areaH: number,
): { left: number; top: number } {
  // A window larger than the area sticks to the top-left instead of going negative.
  const maxLeft = Math.max(0, areaW - boxW)
  const maxTop = Math.max(0, areaH - boxH)
  return {
    left: Math.min(Math.max(0, left), maxLeft),
    top: Math.min(Math.max(0, top), maxTop),
  }
}
