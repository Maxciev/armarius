// @vitest-environment node
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { afterEach, describe, expect, it } from "vitest";
import { providersStandIn } from "./mail-providers-stand-in.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";

const VERIFIER = "a-made-up-word-of-forty-three-letters-at-least";
const LEAVES = { google: "https://www.googleapis.com/auth/gmail.send", microsoft: "https://outlook.office.com/SMTP.Send" };
const PAGES = { google: "accounts.google.com/o/oauth2/v2/auth", microsoft: "login.microsoftonline.com/consumers/oauth2/v2.0/authorize" };
const TOKENS = { google: "oauth2.googleapis.com/token", microsoft: "login.microsoftonline.com/consumers/oauth2/v2.0/token" };
const UPLOAD = "gmail.googleapis.com/upload/gmail/v1/users/me/messages/send?uploadType=resumable";

const open = [];
afterEach(() => open.splice(0).forEach((server) => server.close()));

/** The providers behind the sources' server, and an application waiting for the user to come back. */
async function started() {
  const providers = providersStandIn({ google: "g-id", microsoft: "m-id" }, { google: "someone@gmail.com", microsoft: "someone@outlook.com" });
  const sources = await sourcesStandIn();
  sources.takes = providers.takes;
  const back = [];
  const application = createServer((request, response) => {
    back.push(new URL(request.url, "http://application").searchParams);
    response.end("You are signed in.");
  });
  await new Promise((done) => application.listen(0, "127.0.0.1", done));
  open.push(sources, application);
  const redirect_uri = `http://127.0.0.1:${application.address().port}`;
  const post = (to, form, headers = {}) => fetch(`${sources.url}/${to}`, { method: "POST", body: form && new URLSearchParams(form), headers });
  const page = (provider, change = {}) =>
    `${sources.url}/${PAGES[provider]}?${new URLSearchParams({
      client_id: `${provider[0]}-id`,
      response_type: "code",
      redirect_uri,
      state: "made-up",
      scope: `openid email ${LEAVES[provider]}`,
      code_challenge: createHash("sha256").update(VERIFIER).digest("base64url"),
      code_challenge_method: "S256",
      ...change,
    })}`;
  const exchanged = (provider, change = {}) =>
    post(TOKENS[provider], { grant_type: "authorization_code", client_id: `${provider[0]}-id`, code: back.at(-1).get("code"), code_verifier: VERIFIER, redirect_uri, ...change });
  const renewed = (provider, refresh_token) => post(TOKENS[provider], { grant_type: "refresh_token", client_id: `${provider[0]}-id`, refresh_token });
  return { providers, sources, back, page, post, exchanged, renewed };
}

describe("the mail providers of the runs", () => {
  it.each(["google", "microsoft"])("at %s, the user followed to the page comes back with a code, good once and for its own sign-in", async (provider) => {
    const { providers, back, page, exchanged } = await started();
    expect(await providers.follow(page(provider))).toBe("You are signed in.");
    expect([back[0].get("state"), back[0].get("iss")]).toEqual(["made-up", provider === "google" ? "https://accounts.google.com" : null]);
    const given = await (await exchanged(provider)).json();
    expect(given.scope).toContain(LEAVES[provider]);
    expect(JSON.parse(Buffer.from(given.id_token.split(".")[1], "base64url")).email).toBe(provider === "google" ? "someone@gmail.com" : "someone@outlook.com");
    expect(providers.faults).toEqual([]);
    expect((await exchanged(provider)).status).toBe(400);
    await providers.follow(page(provider));
    expect((await exchanged(provider, { code_verifier: "another" })).status).toBe(400);
    expect(providers.faults).toHaveLength(2);
  });

  it("a page asked without what it needs sends nobody back, and the user may say no", async () => {
    const { providers, back, page } = await started();
    await expect(providers.follow(page("google", { client_id: "another" }))).rejects.toThrow("did not send the user back");
    expect(providers.faults).toEqual(["google's page: client_id"]);
    providers.refuses = true;
    await providers.follow(page("google"));
    expect([back[0].get("error"), back[0].get("code")]).toEqual(["access_denied", null]);
  });

  it("Gmail keeps a message given whole, with a leave that lives", async () => {
    const { providers, sources, page, post, exchanged, renewed } = await started();
    await providers.follow(page("google"));
    const first = await (await exchanged("google")).json();
    const { access_token, refresh_token } = await (await renewed("google", first.refresh_token)).json();
    const letter = "From: someone@gmail.com\r\nTo: Ada <someone@kindle.com>\r\nSubject: Mort\r\n\r\nHere it is.";
    const begin = (token) => post(UPLOAD, null, { Authorization: `Bearer ${token}`, "X-Upload-Content-Length": String(letter.length) });
    const give = async (text) => {
      const to = (await begin(access_token)).headers.get("location");
      return (await fetch(to.replace("https:/", sources.url), { method: "PUT", body: text, headers: { Authorization: `Bearer ${access_token}` } })).status;
    };
    expect(await give(letter)).toBe(200);
    expect(providers.messages.map(({ from, to, subject, text }) => ({ from, to, subject, text }))).toEqual([
      { from: "someone@gmail.com", to: ["someone@kindle.com"], subject: "Mort", text: "Here it is." },
    ]);
    expect(await give(letter.slice(9))).toBe(400);
    expect((await begin("never-given")).status).toBe(401);
    expect(providers.messages).toHaveLength(1);
    // the leave taken back: neither its token nor its renewal is taken any more
    expect((await post("oauth2.googleapis.com/revoke", { token: refresh_token })).status).toBe(200);
    expect(providers.leaves.map((leave) => leave.live)).toEqual([false]);
    expect((await begin(access_token)).status).toBe(401);
    expect(await (await renewed("google", refresh_token)).json()).toMatchObject({ error: "invalid_grant" });
  });

  it("leaves the sources to the sources' own server", async () => {
    const { sources } = await started();
    expect(await (await fetch(`${sources.url}/www.googleapis.com/books/v1/volumes`)).json()).toEqual({ totalItems: 0 });
  });
});
