export type DevToolResult<T> = { ok: true; data: T } | { ok: false; error: string };

export type TimestampUnit = "auto" | "seconds" | "milliseconds";

export type TimestampOutput = {
  seconds: number;
  milliseconds: number;
  localText: string;
  utcText: string;
  isoText: string;
};

export function formatTimestampSnapshot(ms: number): TimestampOutput {
  const date = new Date(ms);
  const pad = (value: number, width = 2) => String(value).padStart(width, "0");
  const localText = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}.${pad(date.getMilliseconds(), 3)}`;
  return {
    seconds: Math.floor(ms / 1000),
    milliseconds: Math.trunc(ms),
    localText,
    utcText: date.toUTCString(),
    isoText: date.toISOString(),
  };
}

export function convertTimestampOrDate(raw: string, unit: TimestampUnit = "auto"): DevToolResult<TimestampOutput> {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { ok: false, error: "请输入 Unix 时间戳或日期时间字符串。" };
  }

  if (/^-?\d+$/.test(trimmed)) {
    const numeric = Number(trimmed);
    if (!Number.isFinite(numeric)) {
      return { ok: false, error: "时间戳数字超出可安全表示的范围。" };
    }
    const digitCount = trimmed.startsWith("-") ? trimmed.length - 1 : trimmed.length;
    const isMs = unit === "milliseconds" || (unit === "auto" && (Math.abs(numeric) >= 1e11 || digitCount >= 12));
    const ms = isMs ? numeric : numeric * 1000;
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) {
      return { ok: false, error: "无法将此时间戳解析为有效日期。" };
    }
    return { ok: true, data: formatTimestampSnapshot(date.getTime()) };
  }

  const normalized = /^\d{4}[-/]\d{1,2}[-/]\d{1,2}\s+\d{1,2}:\d{2}/.test(trimmed)
    ? trimmed.replace(/\//g, "-").replace(/\s+/, "T")
    : trimmed;
  const parsedMs = Date.parse(normalized);
  if (Number.isNaN(parsedMs)) {
    return { ok: false, error: "无法识别该时间格式，可输入秒/毫秒时间戳、YYYY-MM-DD HH:mm:ss 或 ISO 8601。" };
  }
  return { ok: true, data: formatTimestampSnapshot(parsedMs) };
}

export function formatJson(input: string, mode: "pretty" | "minify"): DevToolResult<string> {
  if (!input.trim()) {
    return { ok: false, error: "请输入需要处理的 JSON 内容。" };
  }
  try {
    const parsed: unknown = JSON.parse(input);
    return {
      ok: true,
      data: mode === "pretty" ? JSON.stringify(parsed, null, 2) : JSON.stringify(parsed),
    };
  } catch (error) {
    const detail = error instanceof Error ? error.message : "JSON 语法无效";
    const positionMatch = /position\s+(\d+)/i.exec(detail);
    if (positionMatch) {
      const index = Number(positionMatch[1]);
      if (Number.isFinite(index) && index >= 0 && index <= input.length) {
        const prefix = input.slice(0, index);
        const lines = prefix.split("\n");
        const line = lines.length;
        const column = lines[lines.length - 1].length + 1;
        return { ok: false, error: `JSON 语法错误（第 ${line} 行第 ${column} 列）：${detail}` };
      }
    }
    return { ok: false, error: `JSON 语法错误：${detail}` };
  }
}

export function encodeBase64Utf8(input: string, urlSafe = false): string {
  const bytes = new TextEncoder().encode(input);
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  const base64 = btoa(binary);
  if (!urlSafe) return base64;
  return base64.replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export function decodeBase64Utf8(input: string): DevToolResult<string> {
  const compact = input.trim().replace(/\s+/g, "");
  if (!compact) {
    return { ok: false, error: "请输入需要解码的 Base64 / Base64URL 字符串。" };
  }
  if (!/^[A-Za-z0-9+/_-]+={0,2}$/.test(compact)) {
    return { ok: false, error: "包含非法的 Base64 字符。" };
  }
  let normalized = compact.replace(/-/g, "+").replace(/_/g, "/");
  const remainder = normalized.length % 4;
  if (remainder === 1) {
    return { ok: false, error: "Base64 长度无效（余数为 1）。" };
  }
  if (remainder > 0) {
    normalized += "=".repeat(4 - remainder);
  }
  try {
    const binary = atob(normalized);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      bytes[i] = binary.charCodeAt(i);
    }
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return { ok: true, data: text };
  } catch {
    return { ok: false, error: "Base64 内容损坏或不是有效的 UTF-8 文本。" };
  }
}

export function encodeUrlText(input: string): string {
  return encodeURIComponent(input);
}

export function decodeUrlText(input: string): DevToolResult<string> {
  if (!input) {
    return { ok: false, error: "请输入需要解码的 URL 字符串。" };
  }
  try {
    return { ok: true, data: decodeURIComponent(input) };
  } catch {
    return { ok: false, error: "URL 编码包含非法转义序列（如不完整的 % 编码）。" };
  }
}

export type JwtTimingHint = {
  claim: "exp" | "iat" | "nbf";
  label: string;
  isoText: string;
  localText: string;
};

export type JwtDecodeResult = {
  headerJson: string;
  payloadJson: string;
  signature: string;
  timingHints: JwtTimingHint[];
};

const JWT_CLAIM_LABELS: Record<"exp" | "iat" | "nbf", string> = {
  exp: "过期时间 (exp)",
  iat: "签发时间 (iat)",
  nbf: "生效时间 (nbf)",
};

export function decodeJwtLocal(token: string): DevToolResult<JwtDecodeResult> {
  const trimmed = token.trim();
  if (!trimmed) {
    return { ok: false, error: "请输入需要解码的 JWT 字符串。" };
  }
  const parts = trimmed.split(".");
  if (parts.length !== 3 || !parts[0] || !parts[1]) {
    return { ok: false, error: "JWT 格式无效，需包含由英文句点分隔的三段内容。" };
  }
  const headerDecoded = decodeBase64Utf8(parts[0]);
  if (!headerDecoded.ok) {
    return { ok: false, error: `JWT Header 解码失败：${headerDecoded.error}` };
  }
  const payloadDecoded = decodeBase64Utf8(parts[1]);
  if (!payloadDecoded.ok) {
    return { ok: false, error: `JWT Payload 解码失败：${payloadDecoded.error}` };
  }
  let headerObj: unknown;
  let payloadObj: unknown;
  try {
    headerObj = JSON.parse(headerDecoded.data);
  } catch {
    return { ok: false, error: "JWT Header 不是合法的 JSON 对象。" };
  }
  try {
    payloadObj = JSON.parse(payloadDecoded.data);
  } catch {
    return { ok: false, error: "JWT Payload 不是合法的 JSON 对象。" };
  }
  const timingHints: JwtTimingHint[] = [];
  if (typeof payloadObj === "object" && payloadObj !== null && !Array.isArray(payloadObj)) {
    const record = payloadObj as Record<string, unknown>;
    for (const claim of ["iat", "nbf", "exp"] as const) {
      const value = record[claim];
      if (typeof value === "number" && Number.isFinite(value)) {
        const snapshot = formatTimestampSnapshot(value * 1000);
        timingHints.push({
          claim,
          label: JWT_CLAIM_LABELS[claim],
          isoText: snapshot.isoText,
          localText: snapshot.localText,
        });
      }
    }
  }
  return {
    ok: true,
    data: {
      headerJson: JSON.stringify(headerObj, null, 2),
      payloadJson: JSON.stringify(payloadObj, null, 2),
      signature: parts[2],
      timingHints,
    },
  };
}

export function generateUuids(
  count: number,
  options: { uppercase: boolean; hyphens: boolean },
): string[] {
  const safeCount = Math.max(1, Math.min(20, Math.floor(count)));
  const list: string[] = [];
  for (let i = 0; i < safeCount; i += 1) {
    let id: string = crypto.randomUUID();
    if (!options.hyphens) id = id.replace(/-/g, "");
    if (options.uppercase) id = id.toUpperCase();
    list.push(id);
  }
  return list;
}

export type RgbaColor = {
  r: number;
  g: number;
  b: number;
  a: number;
};

export type ColorOutputs = {
  hex: string;
  hexWithAlpha: string;
  rgb: string;
  hsl: string;
  cssColor: string;
};

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

function clampAlpha(a: number): number {
  return Math.max(0, Math.min(1, Math.round(a * 1000) / 1000));
}

function parseAlphaToken(token: string): number | null {
  const trimmed = token.trim();
  if (trimmed.endsWith("%")) {
    const num = Number(trimmed.slice(0, -1));
    return Number.isFinite(num) ? clampAlpha(num / 100) : null;
  }
  const num = Number(trimmed);
  return Number.isFinite(num) ? clampAlpha(num) : null;
}

function parseRgbChannel(token: string): number | null {
  const trimmed = token.trim();
  if (trimmed.endsWith("%")) {
    const num = Number(trimmed.slice(0, -1));
    return Number.isFinite(num) ? clampByte((num / 100) * 255) : null;
  }
  const num = Number(trimmed);
  return Number.isFinite(num) ? clampByte(num) : null;
}

function hslToRgb(h: number, s: number, l: number): { r: number; g: number; b: number } {
  const hue = ((h % 360) + 360) % 360;
  const sat = Math.max(0, Math.min(100, s)) / 100;
  const light = Math.max(0, Math.min(100, l)) / 100;
  const c = (1 - Math.abs(2 * light - 1)) * sat;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = light - c / 2;
  let rp = 0;
  let gp = 0;
  let bp = 0;
  if (hue < 60) [rp, gp, bp] = [c, x, 0];
  else if (hue < 120) [rp, gp, bp] = [x, c, 0];
  else if (hue < 180) [rp, gp, bp] = [0, c, x];
  else if (hue < 240) [rp, gp, bp] = [0, x, c];
  else if (hue < 300) [rp, gp, bp] = [x, 0, c];
  else [rp, gp, bp] = [c, 0, x];
  return {
    r: clampByte((rp + m) * 255),
    g: clampByte((gp + m) * 255),
    b: clampByte((bp + m) * 255),
  };
}

function rgbToHsl(r: number, g: number, b: number): { h: number; s: number; l: number } {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const delta = max - min;
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (delta !== 0) {
    s = delta / (1 - Math.abs(2 * l - 1));
    if (max === rn) h = 60 * (((gn - bn) / delta) % 6);
    else if (max === gn) h = 60 * ((bn - rn) / delta + 2);
    else h = 60 * ((rn - gn) / delta + 4);
  }
  return {
    h: Math.round((h + 360) % 360),
    s: Math.round(s * 100),
    l: Math.round(l * 100),
  };
}

export function parseColor(input: string): DevToolResult<RgbaColor> {
  const trimmed = input.trim();
  if (!trimmed) {
    return { ok: false, error: "请输入 HEX、RGB(A) 或 HSL(A) 颜色值。" };
  }

  const hexText = trimmed.startsWith("#") ? trimmed.slice(1) : /^[0-9a-fA-F]{3,8}$/.test(trimmed) ? trimmed : null;
  if (hexText !== null) {
    if (!/^[0-9a-fA-F]+$/.test(hexText)) {
      return { ok: false, error: "HEX 颜色包含非十六进制字符。" };
    }
    if (hexText.length === 3 || hexText.length === 4) {
      const r = parseInt(hexText[0] + hexText[0], 16);
      const g = parseInt(hexText[1] + hexText[1], 16);
      const b = parseInt(hexText[2] + hexText[2], 16);
      const a = hexText.length === 4 ? clampAlpha(parseInt(hexText[3] + hexText[3], 16) / 255) : 1;
      return { ok: true, data: { r, g, b, a } };
    }
    if (hexText.length === 6 || hexText.length === 8) {
      const r = parseInt(hexText.slice(0, 2), 16);
      const g = parseInt(hexText.slice(2, 4), 16);
      const b = parseInt(hexText.slice(4, 6), 16);
      const a = hexText.length === 8 ? clampAlpha(parseInt(hexText.slice(6, 8), 16) / 255) : 1;
      return { ok: true, data: { r, g, b, a } };
    }
    return { ok: false, error: "HEX 颜色长度需为 3、4、6 或 8 位。" };
  }

  const rgbMatch = /^rgba?\(\s*([^)]+)\s*\)$/i.exec(trimmed);
  if (rgbMatch) {
    const body = rgbMatch[1].replace(/\s*\/\s*/, ",");
    const parts = body.includes(",") ? body.split(",") : body.trim().split(/\s+/);
    if (parts.length !== 3 && parts.length !== 4) {
      return { ok: false, error: "RGB(A) 需要 3 个通道值，可选第 4 个透明度。" };
    }
    const r = parseRgbChannel(parts[0]);
    const g = parseRgbChannel(parts[1]);
    const b = parseRgbChannel(parts[2]);
    const a = parts.length === 4 ? parseAlphaToken(parts[3]) : 1;
    if (r === null || g === null || b === null || a === null) {
      return { ok: false, error: "RGB(A) 参数中包含无效数值。" };
    }
    return { ok: true, data: { r, g, b, a } };
  }

  const hslMatch = /^hsla?\(\s*([^)]+)\s*\)$/i.exec(trimmed);
  if (hslMatch) {
    const body = hslMatch[1].replace(/\s*\/\s*/, ",");
    const parts = body.includes(",") ? body.split(",") : body.trim().split(/\s+/);
    if (parts.length !== 3 && parts.length !== 4) {
      return { ok: false, error: "HSL(A) 需要色相、饱和度、亮度 3 个参数，可选透明度。" };
    }
    const hRaw = parts[0].trim().replace(/deg$/i, "");
    const sRaw = parts[1].trim().replace(/%$/, "");
    const lRaw = parts[2].trim().replace(/%$/, "");
    const h = Number(hRaw);
    const s = Number(sRaw);
    const l = Number(lRaw);
    const a = parts.length === 4 ? parseAlphaToken(parts[3]) : 1;
    if (!Number.isFinite(h) || !Number.isFinite(s) || !Number.isFinite(l) || a === null) {
      return { ok: false, error: "HSL(A) 参数中包含无效数值。" };
    }
    const { r, g, b } = hslToRgb(h, s, l);
    return { ok: true, data: { r, g, b, a } };
  }

  return { ok: false, error: "不支持的颜色格式，请输入 #RRGGBB、rgb(...) 或 hsl(...)。" };
}

export function formatColorOutputs(color: RgbaColor): ColorOutputs {
  const r = clampByte(color.r);
  const g = clampByte(color.g);
  const b = clampByte(color.b);
  const a = clampAlpha(color.a);
  const toHex = (value: number) => value.toString(16).padStart(2, "0").toUpperCase();
  const hex = `#${toHex(r)}${toHex(g)}${toHex(b)}`;
  const alphaByte = clampByte(a * 255);
  const hexWithAlpha = a < 1 ? `${hex}${toHex(alphaByte)}` : hex;
  const { h, s, l } = rgbToHsl(r, g, b);
  const rgb = a < 1 ? `rgba(${r}, ${g}, ${b}, ${a})` : `rgb(${r}, ${g}, ${b})`;
  const hsl = a < 1 ? `hsla(${h}, ${s}%, ${l}%, ${a})` : `hsl(${h}, ${s}%, ${l}%)`;
  return {
    hex,
    hexWithAlpha,
    rgb,
    hsl,
    cssColor: rgb,
  };
}
