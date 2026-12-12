import { afterEach, describe, expect, it } from "vitest";
import { formatSize } from "./api";
import { i18n } from "./i18n.svelte";
import { doneText, formatDuration, newMeter, percent, runningText, update } from "./transfer";

afterEach(() => {
  i18n.lang = "fr";
});

describe("formatSize", () => {
  it("picks the unit", () => {
    expect(formatSize(512)).toBe("512 o");
    expect(formatSize(1536)).toBe("1.5 Ko");
    expect(formatSize(20 * 1024 * 1024)).toBe("20 Mo");
  });

  it("speaks English", () => {
    i18n.lang = "en";
    expect(formatSize(512)).toBe("512 B");
    expect(formatSize(1536)).toBe("1.5 KB");
  });
});

describe("formatDuration", () => {
  it("writes seconds, minutes and hours", () => {
    expect(formatDuration(45)).toBe("45 s");
    expect(formatDuration(185)).toBe("3 min 05 s");
    expect(formatDuration(3720)).toBe("1 h 02 min");
    expect(formatDuration(-3)).toBe("0 s");
  });
});

describe("meter", () => {
  it("measures the speed over samples of at least 400 ms", () => {
    const m = newMeter(0);
    update(m, 1000, 10_000, 100);
    expect(m.rate).toBe(0); // too early for a sample
    update(m, 4000, 10_000, 1000);
    expect(m.rate).toBe(4000);
    expect(percent(m)).toBe(40);
    // smoothed: 70 % of the previous speed, 30 % of the new one
    update(m, 10_000, 10_000, 2000);
    expect(m.rate).toBeCloseTo(4000 * 0.7 + 6000 * 0.3);
    expect(percent(m)).toBe(100);
  });

  it("describes a running transfer", () => {
    const m = newMeter(0);
    update(m, 0, 4096, 10);
    expect(runningText(m)).toBe("0 o / 4.0 Ko · calcul de la vitesse…");
    update(m, 2048, 4096, 1000);
    expect(runningText(m)).toBe("2.0 Ko / 4.0 Ko · 2.0 Ko/s · reste 1 s");
  });

  it("describes a finished transfer", () => {
    const m = newMeter(0);
    update(m, 4096, 4096, 2000);
    expect(doneText(m, 2000)).toBe("4.0 Ko en 2 s (2.0 Ko/s)");
    expect(doneText(m, 500)).toBe("4.0 Ko");
    i18n.lang = "en";
    expect(doneText(m, 2000)).toBe("4.0 KB in 2 s (2.0 KB/s)");
  });
});
