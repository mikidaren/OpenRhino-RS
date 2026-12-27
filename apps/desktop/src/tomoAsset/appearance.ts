import * as T from "three";

// The static renderer consumes linear RGB per vertex. Cache the texture readback
// once per source map, shared by all placements. The modeling view keeps UVs.
const pixels = new WeakMap<T.Texture, ImageData>();
function readMap(map: T.Texture) {
  let data = pixels.get(map);
  if (!data) {
    const c = document.createElement("canvas");
    const image = map.image;
    const ratio = Math.min(1, 1024 / Math.max(image.width, image.height));
    c.width = Math.max(1, Math.round(image.width * ratio));
    c.height = Math.max(1, Math.round(image.height * ratio));
    const ctx = c.getContext("2d")!;
    ctx.drawImage(image, 0, 0, c.width, c.height);
    data = ctx.getImageData(0, 0, c.width, c.height);
    pixels.set(map, data);
  }
  return data;
}
export function appearance(mesh: T.Mesh, m: T.MeshStandardMaterial) {
  const a = mesh.geometry.attributes;
  const colors = m.vertexColors && a.color;
  const texture = m.map,
    uv = texture && a[texture.channel ? "uv" + texture.channel : "uv"];
  const image = texture && uv && readMap(texture);
  if (!colors && !image) return;
  const coord = new T.Vector2(),
    result = new T.Color(),
    color = new T.Color();
  return (index: number, base: T.Color) => {
    result.copy(base);
    if (colors) result.multiply(color.fromBufferAttribute(colors, index));
    if (image && texture && uv) {
      texture.transformUv(coord.set(uv.getX(index), uv.getY(index)));
      const x = Math.min(image.width - 1, Math.floor(coord.x * image.width)),
        y = Math.min(image.height - 1, Math.floor(coord.y * image.height));
      const k = (y * image.width + x) * 4;
      result.multiply(
        color
          .fromArray(image.data, k)
          .multiplyScalar(1 / 255)
          .convertSRGBToLinear(),
      );
    }
    return result;
  };
}
