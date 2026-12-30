export async function digest(bytes: ArrayBuffer | ArrayBufferView) {
  const input =
    bytes && ArrayBuffer.isView(bytes)
      ? (bytes as ArrayBufferView).buffer.slice(
          (bytes as ArrayBufferView).byteOffset,
          (bytes as ArrayBufferView).byteOffset + (bytes as ArrayBufferView).byteLength,
        )
      : bytes;
  if (!(input instanceof ArrayBuffer)) throw new TypeError("Expected ArrayBuffer");
  const hash = await crypto.subtle.digest("SHA-256", input);
  return Array.from(new Uint8Array(hash), (n) => n.toString(16).padStart(2, "0")).join("");
}