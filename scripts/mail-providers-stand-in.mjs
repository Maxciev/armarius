// Google and Microsoft of a run, standing for the two a mail account can be signed in to
// (docs/MAIL.md, "Signing in without a password"): the page where the user says yes, the exchange of
// the code against a leave to send, its renewal, its taking back, and Gmail's upload, which keeps the
// message. Nothing goes any further, nobody signs in anywhere, and every address is made up.
//
// Armarius, started with `ARMARIUS_SOURCES_AT`, asks one server for everything it would ask the
// internet: this one answers for the providers through the stand-in of the sources (its `takes`).
// It is as strict as the pages read say the real ones are: a code is given once, against the word its
// sign-in began with (PKCE); a token refused is refused everywhere; a message is taken whole or not.

import { createHash } from "node:crypto";
import { opened } from "./mail-stand-in.mjs";

const PROVIDERS = {
  google: {
    page: "GET accounts.google.com/o/oauth2/v2/auth",
    exchange: "POST oauth2.googleapis.com/token",
    leave: "https://www.googleapis.com/auth/gmail.send",
    itself: "https://accounts.google.com",
  },
  microsoft: {
    page: "GET login.microsoftonline.com/consumers/oauth2/v2.0/authorize",
    exchange: "POST login.microsoftonline.com/consumers/oauth2/v2.0/token",
    leave: "https://outlook.office.com/SMTP.Send",
  },
};
const REVOKE = "POST oauth2.googleapis.com/revoke";
const UPLOAD = "gmail.googleapis.com/upload/gmail/v1/users/me/messages/send";

const base64url = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");

/**
 * The two providers, for applications that have these identifiers there. `addresses`: who signs in at
 * each. `messages`: what Gmail took, the oldest first, each as `opened` reads it, with who it is from
 * and to. `leaves`: every leave given, `{ provider, live, tokens }`; `endLeaves` is the user taking
 * them back on their account's page. `refuses`, while set, is the user saying no. `faults`: what was
 * asked in a way the real ones would not take, in words. `follow(url)` is the user, in no browser: it
 * opens the page Armarius gave, says yes, and gives the words of the page they are sent back to.
 */
export function providersStandIn(ids, addresses) {
  const codes = new Map();
  const uploads = new Map();
  const stand = { messages: [], leaves: [], faults: [], refuses: false };
  let made = 0;

  const page = (name, asked) => {
    const { leave, itself } = PROVIDERS[name];
    const wrong = [
      asked.get("client_id") !== ids[name] && "client_id",
      asked.get("response_type") !== "code" && "response_type",
      asked.get("code_challenge_method") !== "S256" && "code_challenge_method",
      !asked.get("code_challenge") && "code_challenge",
      !asked.get("state") && "state",
      !asked.get("scope")?.split(" ").includes(leave) && "scope",
      !/^http:\/\/(127\.0\.0\.1|localhost):\d+\/?$/.test(asked.get("redirect_uri") ?? "") && "redirect_uri",
    ].filter(Boolean);
    if (wrong.length) return fault(`${name}'s page: ${wrong.join(", ")}`, { error: "invalid_request" });
    const back = new URL(asked.get("redirect_uri"));
    if (stand.refuses) back.searchParams.set("error", "access_denied");
    else {
      const code = `code-${++made}`;
      codes.set(code, { name, challenge: asked.get("code_challenge"), redirect: asked.get("redirect_uri") });
      back.searchParams.set("code", code);
    }
    back.searchParams.set("state", asked.get("state"));
    if (itself) back.searchParams.set("iss", itself);
    return { status: 302, headers: { Location: back.href } };
  };

  const fault = (what, body, status = 400) => {
    stand.faults.push(what);
    return { status, body };
  };

  const exchange = (name, form) => {
    if (form.get("client_id") !== ids[name]) return fault(`${name}'s exchange: client_id`, { error: "invalid_client" }, 401);
    let leave;
    if (form.get("grant_type") === "authorization_code") {
      const given = codes.get(form.get("code"));
      codes.delete(form.get("code"));
      const challenge = createHash("sha256")
        .update(form.get("code_verifier") ?? "")
        .digest("base64url");
      if (given?.name !== name || given.challenge !== challenge || given.redirect !== form.get("redirect_uri")) return fault(`${name}'s exchange: the code`, { error: "invalid_grant" });
      leave = { provider: name, live: true, tokens: [] };
      stand.leaves.push(leave);
    } else {
      leave = stand.leaves.find((one) => one.provider === name && one.tokens.some((token) => token.refresh === form.get("refresh_token")));
      // (a leave taken back is not a fault of the question)
      if (!leave?.live) return { status: 400, body: { error: "invalid_grant", error_description: "Token has been expired or revoked." } };
    }
    const n = ++made;
    leave.tokens.push({ access: `access-${n}`, refresh: `refresh-${n}` });
    return {
      status: 200,
      body: {
        token_type: "Bearer",
        access_token: `access-${n}`,
        refresh_token: `refresh-${n}`,
        expires_in: 3600,
        scope: `openid email ${PROVIDERS[name].leave}`,
        id_token: `${base64url({ alg: "none" })}.${base64url({ sub: "1", email: addresses[name] })}.unsigned`,
      },
    };
  };

  const refused = (status, message, reason) => ({ status, body: { error: { code: status, message, errors: [{ message, reason }] } } });
  const upload = (request, asked, body) => {
    const token = /^Bearer (.+)$/.exec(request.headers.authorization ?? "")?.[1];
    if (!stand.leaves.some((leave) => leave.provider === "google" && leave.live && leave.tokens.some((one) => one.access === token)))
      return refused(401, "Request had invalid authentication credentials.", "authError");
    if (request.method === "POST") {
      const size = Number(request.headers["x-upload-content-length"]);
      if (asked.get("uploadType") !== "resumable" || !(size > 0)) return fault("Gmail's upload: how it begins", refused(400, "Bad Request", "badRequest").body);
      const id = `upload-${++made}`;
      uploads.set(id, size);
      return { status: 200, headers: { Location: `https://${UPLOAD}?uploadType=resumable&upload_id=${id}` } };
    }
    const size = uploads.get(asked.get("upload_id"));
    uploads.delete(asked.get("upload_id"));
    if (size !== body.length) return fault(`Gmail's upload: ${body.length} bytes came of ${size}`, refused(400, "Bad Request", "badRequest").body);
    const head = body.subarray(0, body.indexOf("\r\n\r\n")).toString("latin1");
    const said = (name) => new RegExp(`^${name}: *(?:.*<)?([^<>\\r\\n]*)>?`, "im").exec(head)?.[1].trim() ?? "";
    stand.messages.push({ from: said("From"), to: said("To").split(/, */), ...opened(body), raw: body });
    return { status: 200, body: { id: String(stand.messages.length), labelIds: ["SENT"] } };
  };

  /** What is answered to a request, or null when it is for neither of the two. */
  const answer = (request, host, path, asked, body) => {
    const what = `${request.method} ${host}${path}`;
    for (const name of ["google", "microsoft"]) {
      if (what === PROVIDERS[name].page) return page(name, asked);
      if (what === PROVIDERS[name].exchange) return exchange(name, new URLSearchParams(body.toString()));
    }
    if (what === REVOKE) {
      const token = new URLSearchParams(body.toString()).get("token");
      const leave = stand.leaves.find((one) => one.tokens.some((given) => given.refresh === token || given.access === token));
      if (!leave) return fault("Google's taking back: a token it never gave", { error: "invalid_token" });
      leave.live = false;
      return { status: 200, body: {} };
    }
    if (`${host}${path}` === UPLOAD) return upload(request, asked, body);
    return null;
  };

  const hosts = [...Object.values(PROVIDERS).flatMap(({ page, exchange }) => [page, exchange]), REVOKE, `POST ${UPLOAD}`].map((what) => what.split(/[ /]/)[1]);
  /** For `sourcesStandIn`: true when the request is one of the providers', answered here. */
  stand.takes = (request, response, host, path, url) => {
    if (!hosts.includes(host)) return false;
    const pieces = [];
    request.on("data", (piece) => pieces.push(piece));
    request.on("end", () => {
      const { status, headers = {}, body = {} } = answer(request, host, path, url.searchParams, Buffer.concat(pieces)) ?? fault(`${request.method} ${host}${path}`, { error: "not found" }, 404);
      response.writeHead(status, { "Content-Type": "application/json", ...headers });
      response.end(status === 302 ? "" : JSON.stringify(body));
    });
    return true;
  };
  stand.endLeaves = () => stand.leaves.forEach((leave) => (leave.live = false));
  stand.follow = async (url) => {
    const answer = await fetch(url);
    const text = await answer.text();
    if (!answer.redirected) throw new Error(`the provider's page did not send the user back: ${answer.status} ${text}`);
    return text;
  };
  return stand;
}
