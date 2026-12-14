/** Fit only the directional shadow camera. Radius is the viewport's existing
 * horizontal budget. A ray and its ground hit share light-space XY. */
export function sunFrustum(radius: number, minZ: number, maxZ: number, elevation: number) {
  const baseHalf = Math.max(45, radius * 1.25);
  const sin = Math.abs(Math.sin(elevation));
  const cos = Math.abs(Math.cos(elevation));
  const reach = Math.max(Math.abs(minZ), Math.abs(maxZ));
  // Retain the original framing when the vertical extent already fits.
  const targetZ = radius + reach * cos + 0.5 <= baseHalf ? 0 : (minZ + maxZ) / 2;
  const rise = Math.max(maxZ - targetZ, targetZ - minZ);
  const half = Math.max(baseHalf, radius + rise * cos + 0.5);
  const depth = radius * cos + rise * sin;
  const r = Math.max(100, radius * 2.2, depth + 2);
  const near = Math.max(1, r - Math.max(baseHalf * 2.2, depth + 1));

  // Limit grazing rays by the finite receiver, not an unbounded cotangent.
  const receiverZ = Math.min(-0.01, minZ - 0.02);
  const receiverRadius = Math.SQRT2 * Math.max(300, baseHalf * 2);
  const groundDepth = Math.min(
    receiverRadius * cos + Math.abs(targetZ - receiverZ) * sin,
    sin > 0 ? depth + (maxZ - receiverZ) / sin : Infinity,
  );
  const far = r + Math.max(baseHalf * 3, depth + 1, groundDepth + 1);
  return { half, r, targetZ, near, far };
}
