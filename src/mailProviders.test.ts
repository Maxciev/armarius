// The mail providers of the list: found by the address, and the account made of them.
import { describe, expect, it } from "vitest";
import { OTHER, PROVIDERS, accountAt, isAddress, providerAt, providerOf, sentThroughMicrosoft } from "./mailProviders";

describe("the mail providers", () => {
  it("are found by the address, in any country, and not by a name that only looks like theirs", () => {
    const at = (address: string) => providerAt(address)?.id ?? null;
    expect(at("someone@gmail.com")).toBe("gmail");
    expect(at("Someone@GMX.de")).toBe("gmx-net");
    expect(at("someone@gmx.fr")).toBe("gmx-com");
    expect(at("someone@yahoo.co.uk")).toBe("yahoo");
    expect(at("someone@hotmail.fr")).toBe("outlook");
    // (Yahoo! Japan is another house)
    expect(at("someone@yahoo.co.jp")).toBeNull();
    expect(at("someone@yahoo.example.com")).toBeNull();
    expect(at("someone@example.com")).toBeNull();
    expect(at("someone@gmail")).toBeNull();
  });

  it("sign in with the whole address, but for La Poste", () => {
    const account = (address: string) => accountAt(providerAt(address)!.server!, address);
    expect(account("someone@gmail.com")).toEqual({ address: "someone@gmail.com", host: "smtp.gmail.com", port: 465, security: "tls", username: "someone@gmail.com", signIn: null });
    expect(account("someone@laposte.net")).toEqual({ address: "someone@laposte.net", host: "smtp.laposte.net", port: 587, security: "starttls", username: "someone", signIn: null });
  });

  it("are known again from the account saved; a server typed by hand is another's", () => {
    for (const provider of PROVIDERS) if (provider.server) expect(providerOf(accountAt(provider.server, "someone@example.com")).id).toBe(provider.id);
    expect(providerOf({ address: "someone@example.com", host: "smtp.example.com", port: 465, security: "tls", username: "someone", signIn: null }).id).toBe(OTHER);
  });

  it("signed in to, are known by where, whatever the server the account goes by", () => {
    const at = (signIn: "google" | "microsoft") => providerOf({ address: "someone@example.com", host: "smtp.example.com", port: 587, security: "starttls", username: "someone", signIn }).id;
    expect([at("google"), at("microsoft")]).toEqual(["gmail", "outlook"]);
  });

  it("a Microsoft account is told from its address: of Microsoft's, or of another house", () => {
    const through = (signIn: "google" | "microsoft" | null, address: string) =>
      sentThroughMicrosoft({ address, host: "smtp-mail.outlook.com", port: 587, security: "starttls", username: address, signIn });
    for (const theirs of ["someone@outlook.com", "someone@hotmail.fr", "someone@live.co.uk", "Someone@MSN.com"]) expect([theirs, through("microsoft", theirs)]).toEqual([theirs, false]);
    for (const another of ["someone@gmail.com", "someone@example.org", "someone@outlook.example.com"]) expect([another, through("microsoft", another)]).toEqual([another, true]);
    // (only Microsoft sends for an address it does not hold: Google's own domains are its to send for)
    expect([through("google", "someone@example.org"), through(null, "someone@gmail.com")]).toEqual([false, false]);
  });

  it("each go by a secure connection on its usual port, and a page is opened over https", () => {
    for (const { server, appPassword, switchedOn } of PROVIDERS) {
      if (server) expect(server.port).toBe(server.security === "tls" ? 465 : 587);
      if (appPassword) expect(appPassword).toMatch(/^https:\/\//);
      if (switchedOn) expect(switchedOn).toMatch(/^https:\/\//);
    }
  });

  it("an address is told from what is not one", () => {
    for (const good of ["someone@example.com", "some.one+books@mail.example.co.uk"]) expect(isAddress(good)).toBe(true);
    for (const bad of ["", "someone", "someone@", "@example.com", "someone@example", "some one@example.com", "a@b@example.com", "someone@example..com"]) expect(isAddress(bad)).toBe(false);
  });
});
