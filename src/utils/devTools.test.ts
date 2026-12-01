import assert from "node:assert/strict";
import {
  convertTimestampOrDate,
  decodeBase64Utf8,
  decodeJwtLocal,
  decodeUrlText,
  encodeBase64Utf8,
  encodeUrlText,
  formatColorOutputs,
  formatJson,
  generateUuids,
  parseColor,
} from "./devTools.ts";

// 1. Timestamp <-> Date
const tsSec = convertTimestampOrDate("1700000000", "auto");
assert.ok(tsSec.ok);
assert.equal(tsSec.data.seconds, 1700000000);
assert.equal(tsSec.data.milliseconds, 1700000000000);
assert.equal(tsSec.data.isoText, "2023-11-14T22:13:20.000Z");

const tsMs = convertTimestampOrDate("1700000000123", "auto");
assert.ok(tsMs.ok);
assert.equal(tsMs.data.milliseconds, 1700000000123);

const isoParsed = convertTimestampOrDate("2023-11-14T22:13:20.000Z");
assert.ok(isoParsed.ok);
assert.equal(isoParsed.data.seconds, 1700000000);

assert.equal(convertTimestampOrDate("not-a-time").ok, false);

// 2. JSON format / minify
const pretty = formatJson('{"b":2,"a":[1,true]}', "pretty");
assert.ok(pretty.ok);
assert.equal(pretty.data, '{\n  "b": 2,\n  "a": [\n    1,\n    true\n  ]\n}');

const minified = formatJson(pretty.data, "minify");
assert.ok(minified.ok);
assert.equal(minified.data, '{"b":2,"a":[1,true]}');

assert.equal(formatJson('{\n  "a":\n}', "pretty").ok, false);

// 3. Base64 UTF-8 (standard & URL-safe)
const sampleText = "你好，Icon Manager ☯️";
const b64Std = encodeBase64Utf8(sampleText, false);
const b64Url = encodeBase64Utf8(sampleText, true);
assert.equal(b64Url.includes("+"), false);
assert.equal(b64Url.includes("/"), false);
assert.equal(b64Url.includes("="), false);

const decStd = decodeBase64Utf8(b64Std);
assert.ok(decStd.ok);
assert.equal(decStd.data, sampleText);

const decUrl = decodeBase64Utf8(b64Url);
assert.ok(decUrl.ok);
assert.equal(decUrl.data, sampleText);

assert.equal(decodeBase64Utf8("%%%").ok, false);

// 4. URL codec
const encodedUrl = encodeUrlText("a=1&q=中文 空格");
assert.equal(encodedUrl, "a%3D1%26q%3D%E4%B8%AD%E6%96%87%20%E7%A9%BA%E6%A0%BC");
const decodedUrl = decodeUrlText(encodedUrl);
assert.ok(decodedUrl.ok);
assert.equal(decodedUrl.data, "a=1&q=中文 空格");
assert.equal(decodeUrlText("%E0%A4%A").ok, false);

// 5. JWT local decode
const jwtHeader = encodeBase64Utf8(JSON.stringify({ alg: "HS256", typ: "JWT" }), true);
const jwtPayload = encodeBase64Utf8(
  JSON.stringify({ sub: "user-1", name: "开发者", iat: 1700000000, exp: 1700003600 }),
  true,
);
const jwt = decodeJwtLocal(`${jwtHeader}.${jwtPayload}.sig-part`);
assert.ok(jwt.ok);
assert.ok(jwt.data.headerJson.includes('"HS256"'));
assert.ok(jwt.data.payloadJson.includes('"开发者"'));
assert.equal(jwt.data.timingHints.length, 2);
assert.equal(jwt.data.signature, "sig-part");
assert.equal(decodeJwtLocal("only.two").ok, false);

// 6. UUID generation
const uuids = generateUuids(5, { uppercase: false, hyphens: true });
assert.equal(uuids.length, 5);
assert.equal(new Set(uuids).size, 5);
for (const id of uuids) {
  assert.match(id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
}
const compactUpper = generateUuids(1, { uppercase: true, hyphens: false })[0];
assert.match(compactUpper, /^[0-9A-F]{32}$/);

// 7. Color converter
const fromHex = parseColor("#d9b66a");
assert.ok(fromHex.ok);
const outHex = formatColorOutputs(fromHex.data);
assert.equal(outHex.hex, "#D9B66A");
assert.equal(outHex.rgb, "rgb(217, 182, 106)");

const fromRgba = parseColor("rgba(217, 182, 106, 0.5)");
assert.ok(fromRgba.ok);
assert.equal(formatColorOutputs(fromRgba.data).hexWithAlpha, "#D9B66A80");

const fromHsl = parseColor("hsl(41, 60%, 63%)");
assert.ok(fromHsl.ok);
assert.ok(formatColorOutputs(fromHsl.data).hsl.startsWith("hsl(41,"));

assert.equal(parseColor("#12").ok, false);
assert.equal(parseColor("rgb(1, 2)").ok, false);

console.log("devTools tests passed");
