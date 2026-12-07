import { describe, expect, it } from "vitest";
import { currentLine, lineWords, sungWords } from "./useLyrics";

const lines = [1000, 4000, 9000].map((timeMs, i) => ({ timeMs, text: `l${i}` }));

describe("currentLine", () => {
  it("finds the line being sung", () => {
    expect(currentLine(lines, 0)).toBe(-1);
    expect(currentLine(lines, 1000)).toBe(0);
    expect(currentLine(lines, 3999)).toBe(0);
    expect(currentLine(lines, 4000)).toBe(1);
    expect(currentLine(lines, 999_999)).toBe(2);
    expect(currentLine([], 5000)).toBe(-1);
  });
});

describe("sungWords", () => {
  const song = [
    { timeMs: 10_000, text: "netes eluhku mili deres" },
    { timeMs: 14_000, text: "next line" },
  ];
  it("reveals words as the line is sung (estimated from word length)", () => {
    expect(sungWords(song, 0, 10_000)).toEqual(["netes"]);
    expect(sungWords(song, 0, 10_500)).toEqual(["netes"]);
    expect(sungWords(song, 0, 11_000)).toEqual(["netes", "eluhku"]);
    expect(sungWords(song, 0, 13_500)).toEqual(["netes", "eluhku", "mili", "deres"]);
  });
  it("uses exact word timing when the lyrics have it", () => {
    const timed = [{ timeMs: 0, text: "a b", words: [{ timeMs: 0, text: "a" }, { timeMs: 2000, text: "b" }] }];
    expect(sungWords(timed, 0, 1999)).toEqual(["a"]);
    expect(sungWords(timed, 0, 2000)).toEqual(["a", "b"]);
  });
  it("doesn't stretch a line across a long instrumental gap", () => {
    const gap = [{ timeMs: 0, text: "short" }, { timeMs: 60_000, text: "later" }];
    expect(sungWords(gap, 0, 0)).toEqual(["short"]);
  });
});

describe("lineWords", () => {
  it("lists the whole line, matching sungWords' words", () => {
    const song = [{ timeMs: 0, text: " netes  eluhku " }];
    expect(lineWords(song, 0)).toEqual(["netes", "eluhku"]);
    expect(sungWords(song, 0, 999_999)).toEqual(lineWords(song, 0));
    expect(lineWords(song, 5)).toEqual([]);
  });
});
