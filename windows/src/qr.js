// Minimal self-contained ISO/IEC 18004 QR Code SVG generator (Byte mode, ECC-L, V1-V10)
// Zero external dependencies, zero network calls.
window.MoonQR = (function () {
  const GF_EXP = new Uint8Array(512);
  const GF_LOG = new Uint8Array(256);
  let x = 1;
  for (let i = 0; i < 255; i++) {
    GF_EXP[i] = x;
    GF_LOG[x] = i;
    x <<= 1;
    if (x & 0x100) x ^= 0x11d;
  }
  for (let i = 255; i < 512; i++) GF_EXP[i] = GF_EXP[i - 255];

  function gfMul(a, b) {
    return a === 0 || b === 0 ? 0 : GF_EXP[GF_LOG[a] + GF_LOG[b]];
  }

  function rsGenPoly(ecCount) {
    let poly = [1];
    for (let i = 0; i < ecCount; i++) {
      const next = new Array(poly.length + 1).fill(0);
      for (let j = 0; j < poly.length; j++) {
        next[j] ^= poly[j];
        next[j + 1] ^= gfMul(poly[j], GF_EXP[i]);
      }
      poly = next;
    }
    return poly;
  }

  function rsEncode(data, ecCount) {
    const gen = rsGenPoly(ecCount);
    const rem = new Uint8Array(ecCount);
    for (let i = 0; i < data.length; i++) {
      const factor = data[i] ^ rem[0];
      for (let j = 0; j < ecCount - 1; j++) rem[j] = rem[j + 1];
      rem[ecCount - 1] = 0;
      if (factor !== 0) {
        for (let j = 0; j < ecCount; j++) rem[j] ^= gfMul(gen[j + 1], factor);
      }
    }
    return rem;
  }

  // [version, totalCodewords, ecPerBlock, numBlocksGroup1, dataPerBlock1, numBlocksGroup2, dataPerBlock2, alignPositions]
  const VERSIONS = [
    [1, 26, 7, 1, 19, 0, 0, []],
    [2, 44, 10, 1, 34, 0, 0, [6, 18]],
    [3, 70, 15, 1, 55, 0, 0, [6, 22]],
    [4, 100, 20, 1, 80, 0, 0, [6, 26]],
    [5, 134, 26, 1, 108, 0, 0, [6, 30]],
    [6, 172, 18, 2, 68, 0, 0, [6, 34]],
    [7, 196, 20, 2, 78, 0, 0, [6, 22, 38]],
    [8, 242, 24, 2, 97, 0, 0, [6, 24, 42]],
    [9, 292, 30, 2, 116, 0, 0, [6, 26, 46]],
    [10, 346, 18, 2, 68, 2, 69, [6, 28, 50]],
  ];

  function encode(text) {
    const bytes = new TextEncoder().encode(text.slice(0, 260));
    let spec = null;
    for (const v of VERSIONS) {
      const cap = v[3] * v[4] + v[5] * v[6];
      const hdrBytes = v[0] < 10 ? 2 : 3;
      if (bytes.length + hdrBytes <= cap) {
        spec = v;
        break;
      }
    }
    if (!spec) spec = VERSIONS[VERSIONS.length - 1];
    const [ver, , ecPerBlock, g1Count, g1Data, g2Count, g2Data, align] = spec;
    const totalData = g1Count * g1Data + g2Count * g2Data;
    const maxPayload = totalData - (ver < 10 ? 2 : 3);
    const payload = bytes.slice(0, maxPayload);

    const bits = [];
    const pushBits = (val, len) => {
      for (let i = len - 1; i >= 0; i--) bits.push((val >>> i) & 1);
    };
    pushBits(0b0100, 4); // Byte mode
    pushBits(payload.length, ver < 10 ? 8 : 16);
    for (const b of payload) pushBits(b, 8);
    const maxBits = totalData * 8;
    for (let i = 0; i < 4 && bits.length < maxBits; i++) bits.push(0);
    while (bits.length % 8 !== 0) bits.push(0);
    let padToggle = 0;
    while (bits.length < maxBits) {
      pushBits(padToggle ? 0x11 : 0xec, 8);
      padToggle ^= 1;
    }

    const codewords = new Uint8Array(totalData);
    for (let i = 0; i < totalData; i++) {
      let b = 0;
      for (let j = 0; j < 8; j++) b = (b << 1) | bits[i * 8 + j];
      codewords[i] = b;
    }

    const blocks = [];
    const ecBlocks = [];
    let offset = 0;
    for (let i = 0; i < g1Count; i++) {
      const d = codewords.slice(offset, offset + g1Data);
      offset += g1Data;
      blocks.push(d);
      ecBlocks.push(rsEncode(d, ecPerBlock));
    }
    for (let i = 0; i < g2Count; i++) {
      const d = codewords.slice(offset, offset + g2Data);
      offset += g2Data;
      blocks.push(d);
      ecBlocks.push(rsEncode(d, ecPerBlock));
    }

    const finalBytes = [];
    const maxBlockLen = Math.max(g1Data, g2Data);
    for (let i = 0; i < maxBlockLen; i++) {
      for (const blk of blocks) if (i < blk.length) finalBytes.push(blk[i]);
    }
    for (let i = 0; i < ecPerBlock; i++) {
      for (const ec of ecBlocks) finalBytes.push(ec[i]);
    }

    const size = ver * 4 + 17;
    const mat = Array.from({ length: size }, () => new Int8Array(size).fill(-1));
    const isFunc = Array.from({ length: size }, () => new Uint8Array(size));

    const setMod = (r, c, v, fn = true) => {
      if (r < 0 || c < 0 || r >= size || c >= size) return;
      mat[r][c] = v ? 1 : 0;
      if (fn) isFunc[r][c] = 1;
    };

    const drawFinder = (r0, c0) => {
      for (let dr = -1; dr <= 7; dr++) {
        for (let dc = -1; dc <= 7; dc++) {
          const r = r0 + dr, c = c0 + dc;
          if (r < 0 || c < 0 || r >= size || c >= size) continue;
          const dark =
            dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6 &&
            (dr === 0 || dr === 6 || dc === 0 || dc === 6 || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
          setMod(r, c, dark, true);
        }
      }
    };
    drawFinder(0, 0);
    drawFinder(0, size - 7);
    drawFinder(size - 7, 0);

    for (let i = 8; i < size - 8; i++) {
      setMod(6, i, i % 2 === 0, true);
      setMod(i, 6, i % 2 === 0, true);
    }

    for (const r0 of align) {
      for (const c0 of align) {
        if (isFunc[r0][c0]) continue;
        for (let dr = -2; dr <= 2; dr++) {
          for (let dc = -2; dc <= 2; dc++) {
            const dark = Math.max(Math.abs(dr), Math.abs(dc)) !== 1;
            setMod(r0 + dr, c0 + dc, dark, true);
          }
        }
      }
    }

    // Reserve format info + dark module
    for (let i = 0; i <= 8; i++) {
      if (i !== 6) {
        isFunc[8][i] = 1;
        isFunc[i][8] = 1;
      }
    }
    for (let i = 0; i < 8; i++) {
      isFunc[8][size - 1 - i] = 1;
      isFunc[size - 1 - i][8] = 1;
    }
    setMod(size - 8, 8, 1, true);

    // Reserve version info for V7+
    if (ver >= 7) {
      const VER_BITS = { 7: 0x07c94, 8: 0x085bc, 9: 0x09a99, 10: 0x0a4d3 };
      const vb = VER_BITS[ver];
      for (let i = 0; i < 18; i++) {
        const bit = (vb >>> i) & 1;
        const r = Math.floor(i / 3);
        const c = size - 11 + (i % 3);
        setMod(r, c, bit, true);
        setMod(c, r, bit, true);
      }
    }

    // Place data bits with mask 0 ((r + c) % 2 === 0)
    let bitIdx = 0;
    const totalBits = finalBytes.length * 8;
    for (let right = size - 1; right >= 1; right -= 2) {
      if (right === 6) right = 5;
      const upward = ((right + 1) & 2) === 0;
      for (let vert = 0; vert < size; vert++) {
        const r = upward ? size - 1 - vert : vert;
        for (let j = 0; j < 2; j++) {
          const c = right - j;
          if (isFunc[r][c]) continue;
          let bit = 0;
          if (bitIdx < totalBits) {
            bit = (finalBytes[bitIdx >>> 3] >>> (7 - (bitIdx & 7))) & 1;
            bitIdx++;
          }
          if ((r + c) % 2 === 0) bit ^= 1;
          mat[r][c] = bit;
        }
      }
    }

    // Format info for ECC-L (01) + Mask 0 (000) -> 0x77c4 (15 bits)
    const fmt = 0x77c4;
    for (let i = 0; i < 15; i++) {
      const bit = (fmt >>> i) & 1;
      if (i < 6) mat[i][8] = bit;
      else if (i < 8) mat[i + 1][8] = bit;
      else mat[size - 15 + i][8] = bit;

      if (i < 8) mat[8][size - 1 - i] = bit;
      else if (i < 9) mat[8][15 - i] = bit;
      else mat[8][14 - i] = bit;
    }

    return { size, mat };
  }

  function toSvg(text, px = 200) {
    const { size, mat } = encode(text);
    const pad = 4;
    const vb = size + pad * 2;
    let d = '';
    for (let r = 0; r < size; r++) {
      for (let c = 0; c < size; c++) {
        if (mat[r][c] === 1) {
          d += `M${c + pad},${r + pad}h1v1h-1z`;
        }
      }
    }
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vb} ${vb}" width="${px}" height="${px}" shape-rendering="crispEdges"><rect width="${vb}" height="${vb}" fill="#ffffff"/><path d="${d}" fill="#0b0d14"/></svg>`;
  }

  return { toSvg };
})();
