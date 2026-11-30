import { describe, expect, it } from "vitest";
import { CONTACT, reportAddress, systemName } from "./report";

describe("reporting a problem", () => {
  it("names the system and nothing else", () => {
    expect(systemName("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0")).toBe("Windows NT 10.0");
    expect(systemName("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15")).toBe("Mac OS X 14.5");
    expect(systemName("Mozilla/5.0 (X11; Linux x86_64)")).toBe("Linux");
    expect(systemName("something else")).toBe("?");
  });

  it("writes the message's address with its subject and first lines", () => {
    const address = reportAddress("Armarius 0.2.1 : ", "Ce qui s’est passé :\n\n—\nArmarius 0.2.1 · Windows NT 10.0");
    expect(address.startsWith(`mailto:${CONTACT}?subject=`)).toBe(true);
    expect(decodeURIComponent(address.split("&body=")[1])).toContain("Ce qui s’est passé :\n\n—");
    // a "&" in the text cannot cut the message short
    expect(reportAddress("a & b", "c&d=e")).toBe(`mailto:${CONTACT}?subject=a%20%26%20b&body=c%26d%3De`);
  });
});
