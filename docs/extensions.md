# Writing Zasbar extensions

An extension adds commands to Zasbar. It is a folder with two files, written in JavaScript, plus
optional icons and translations.
A complete example is in [examples/extensions/github](../examples/extensions/github).

## Install

Copy the folder to `%LOCALAPPDATA%\zasbar\extensions\<id>`. The id is the folder name: lowercase
letters, digits and hyphens. Then turn it on in **Settings → Extensions**. Nothing runs until
you do, and Zasbar shows the domains it will be able to reach.

## `zasbar.json`

```json
{
  "api": 4,
  "icon": "icon.svg",
  "title": "GitHub",
  "description": "Search repositories",
  "version": "1.0.0",
  "author": "you",
  "commands": [{ "name": "searchRepos", "title": "Search Repositories" }],
  "network": ["api.github.com"],
  "preferences": [{ "name": "token", "title": "Token", "type": "password" }]
}
```

- `api` is the API version: 7. Older extensions keep working; detail views, forms and typed
  preferences need 2, icons and translations need 3, programs, secrets and memory need 4, a program inside a folder of its zip needs 5, signing in needs 6, `random` needs 7.
- `icon`: optional, see [Icons](#icons). A command can have its own.
- `commands`: 1 to 20. `name` is the function to call: letters, digits and `_`.
- `network`: exact domain names. No wildcards, ports, IP addresses or `localhost`.
  Changing this list turns the extension off until the user approves it again. Adding a domain also
  erases the saved preferences, so a token never reaches a domain the user did not give it to.
  `open` asks the user first unless the address is `https` on one of these domains, so list the
  sites you link to.
- `preferences`: optional settings the user fills in. They take the same types and properties as
  form fields (see below). `password` hides the value and stores it encrypted for the Windows user.

## `index.js`

One file, an ES module. Each command is an exported function that receives what the user typed
and returns a view, usually a list. It is called when the command opens (with `""`) and after the user stops
typing.

```js
import { list, open, copy, action, preferences } from "zasbar";

export async function searchRepos(query) {
  const res = await fetch(`https://api.github.com/search/repositories?q=${encodeURIComponent(query)}`);
  const { items } = await res.json();
  return list(items.map(r => ({
    title: r.full_name,
    detail: `★ ${r.stargazers_count}`,
    actions: [open(r.html_url), copy(r.html_url)],
  })));
}
```

## Icons

`"icon": "icon.svg"`, or `{ "light": "a.svg", "dark": "b.svg" }` when one file does not read on both
themes. A command without `icon` uses the extension's one.

- A file in the extension folder itself, `.svg` or `.png`, up to 64 KB. PNG up to 128×128.
- An SVG cannot use `<image>`, `<use>`, `<marker>`, `<pattern>`, `<!DOCTYPE>` or an `href` that does not start with `#`.
- A missing or rejected icon leaves the default one.

## Translations

Add `lang/<language>.json` (today `es`), a flat object from your English text to the translation,
up to 64 KB:

```json
{ "Search Repositories": "Buscar repositorios", "Created #{number}": "Creada #{number}" }
```

Zasbar translates the title, description, command titles and preference titles, help and option
titles by itself. In your code use `t("Created #{number}", { number })`; `language` is the current
code. What has no translation stays in English.

## API

| Name | What it does |
|------|--------------|
| `list(items)` | Each item has a `title`, an optional `detail` and optional `actions` |
| `open(url)` | Action: open an `http` or `https` page in the browser |
| `copy(text, { secret })` | Action: copy text; see [Secrets](#secrets) |
| `random(count)` | `count` secure random bytes (up to 1024), for passwords and ids; `Math.random` is not safe for that |
| `run(name, args, { env, input })` | Runs a declared program, see [Programs](#programs) |
| `oauth.token` | The access token, see [Signing in](#signing-in) |
| `memory` | `set`, `get` and `remove` values kept for a while, see [Secrets](#secrets) |
| `action(title, fn, { confirm, danger })` | Action: run your code, see below |
| `detail({ title, markdown, actions })` | A view with a Markdown text |
| `form({ title, fields, submit, submitTitle })` | A view with fields to fill in |
| `t(text, values)` | The text in the user's language, with its `{name}` holes filled |
| `language` | `en`, `es`… |
| `preferences` | The values the user typed, by name. Missing ones are `undefined` |
| `fetch(url, { method, headers, body })` | Returns `status`, `ok`, `text()` and `json()` |

Actions run only when the user picks them. Enter runs the first one; the rest are in the actions
menu (Ctrl+K or right click). Each item can have one `open`, one `copy` and up to five `action`.

### Running code

```js
action("Close issue", async () => {
  await fetch(issue.url, { method: "PATCH", headers, body: JSON.stringify({ state: "closed" }) });
}, { confirm: "Close this issue?", danger: true })
```

When the function returns, Zasbar asks the command for its list again and the window stays open.
`confirm` is a question shown before running; `danger` paints the button red. Use both for
anything that cannot be undone. If the user closes the window while it runs, it still finishes,
within the time limit. The function cannot open pages or copy text: use `open` and `copy`.

### Views

A command returns a view: `list`, `detail` or `form`. An action or a form submit can return one too,
and Zasbar opens it on top; Esc goes back. Up to 8 views can be open.

- When an action returns a view, that action is called again to refresh it (for example after
  another action runs on it). An action that opens a view must not change anything.
- When an action returns nothing, the view it was run from is refreshed.
- When `submit` returns nothing, the form closes and the view below is refreshed; if there is
  none, the window closes. When it throws,
  the form stays with what the user typed and shows the message.

### Detail

Headings, paragraphs, lists, horizontal rules, bold, italic, strikethrough, links, inline code, code blocks and
tables. Images and HTML are removed. The text is cut at 100 KB. Links follow the same rule as
`open`. Tables with more than 6 columns are shown as one block per row.

```js
return detail({ title: "README", markdown, actions: [open(url)] });
```

### Forms and fields

```js
return form({
  title: "Create Issue",
  submitTitle: "Create issue",
  fields: [
    text("title", "Title", { required: true }),
    select("label", "Label", ["bug", { value: "enhancement", title: "Feature" }]),
    date("due", "Due date", { help: "Optional" }),
  ],
  submit: async values => { /* values.title, values.label, values.due */ },
});
```

| Field | Value |
|-------|-------|
| `text`, `textarea`, `password` | string |
| `toggle` | boolean |
| `date` | `"YYYY-MM-DD"` |
| `select(name, title, options)` | the chosen value |
| `multiselect(name, title, options)` | array of values |

The last argument of each is `{ required, help, value }`; `value` is the initial one. Empty fields
are not sent. A form has at most 20 fields, and a list of options at most 200. The user sends it
with Ctrl+Enter or the button; Zasbar checks the required fields first.

`fetch` only reaches HTTPS on the domains in `network`, including every redirect. It does not
keep cookies. You cannot set the `Host`, `Cookie` or `Content-Length` headers.

## Programs

An extension can use a command line program. Zasbar downloads it when the user turns the extension
on, checks it and runs it, so there is nothing to install by hand.

```json
"programs": [{
  "name": "jq",
  "url": "https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-windows-amd64.exe",
  "sha256": "a6fc67fedaf9128a3309a1e2ebb8b986aeccf70122ee46d2cb4849e423f0c627",
  "size": 1035264,
  "file": "jq.exe"
}]
```

- Up to 3. `url` must be a `.exe` or `.zip` in the GitHub releases of a project, up to 100 MB.
- `sha256` and `size` are those of that download. `file` is the `.exe` to run; in a `.zip` it can be
  inside folders (`bin/gh.exe`, with `/` and `api` 5). Only that file is extracted, so it has to work
  on its own, without DLLs or other files next to it.
- Changing `url` or `sha256` turns the extension off until the user approves it again.
- **A program runs with the user's permissions.** The `network` limit does not apply to it, and the
  approval dialog says so.
- The user can point to their own `.exe` in Settings instead.

```js
const { code, stdout, stderr } = await run("jq", ["."], { input: json });
```

There is no shell: each argument arrives as written. `env` adds to the environment. Pass secrets
through `env` or `input`, never as arguments, which other processes can read. A call ends within the
20 seconds of the command and returns up to 5 MB; a non-zero `code` is not an error. A complete
example is in [examples/extensions/jq](../examples/extensions/jq).

What the program saves on its own (a signed-in session, for instance) is not removed when the
extension is uninstalled.

## Secrets

`copy(password, { secret: true })` keeps the text out of the clipboard histories and erases it
after 30 seconds, if it is still on the clipboard.

`memory.set("session", key, { minutes: 10 })` keeps a value between openings of the command without
writing it to disk; `memory.get` returns `undefined` once it expires. 15 minutes by default, 60 at
most, up to 8 values of 4 KB. It is cleared when the extension is turned off, updated or removed,
and when Zasbar closes.

## Signing in

An extension can use an OAuth 2.0 account. It declares the provider and Zasbar does the sign-in,
keeps the session encrypted and renews it.

```json
"oauth": {
  "name": "Google",
  "authorize": "https://accounts.google.com/o/oauth2/v2/auth",
  "token": "https://oauth2.googleapis.com/token",
  "clientId": "…",
  "scopes": ["https://www.googleapis.com/auth/calendar.events.readonly"]
}
```

- `authorize` opens the browser (authorization code with PKCE). The provider must allow
  `http://127.0.0.1:<port>/callback`, the redirect Zasbar uses. Register the app as a desktop or
  public client.
- `device` in its place shows a code to type on the provider's website (GitHub supports it; enable
  it in the app's settings).
- `clientId` and `clientSecret` are optional: without them, each user sets their own app in
  Settings. A secret written in a manifest is public; only use one the provider treats as such.
- `params` adds parameters to the `authorize` address, and `port` fixes the redirect port for
  providers that need the exact address.
- Every address must be `https`. Changing the provider, the client or the scopes asks the user
  again, as does adding a network domain.

The command only runs with a valid session:

```js
import { oauth } from "zasbar";
await fetch(url, { headers: { Authorization: `Bearer ${oauth.token}` } });
```

The refresh token and the client secret never reach the extension. Signing out removes the session
from the computer; it does not revoke it at the provider. A complete example is in
[examples/extensions/calendar](../examples/extensions/calendar).

## Checking before publishing

```powershell
& "$env:LOCALAPPDATA\Programs\Zasbar\zasbar.exe" --check .\my-extension | Out-String
```

It prints a JSON report with `errors`, `warnings` and, when there are no errors, the `card` of the
extension, and exits with code 1 otherwise. To be publishable an extension also needs:

- A `README.md`, an icon and a `version` like `1.0.0`.
- At most 30 files and 3 MB. The only subfolders are `lang/` and `screenshots/`, and names use
  letters, digits, `.`, `_` and `-`.
- Optionally, up to 3 screenshots in `screenshots/`: PNG, up to 1000×625 and 500 KB each. The store
  shows them on the extension's page, in name order; they are not installed with it.

## This is not Node

There is no `require`, `process`, file system or timers, and the only programs are the declared ones. npm packages work
only if they are plain JavaScript, need nothing from Node or the browser, and you bundle them
into `index.js`. TypeScript must be compiled before publishing.

## Limits

32 MB of memory, 20 seconds per call, 15 seconds and 5 MB per request, 5 redirects, 50 results,
2 MB for `index.js`. Requests run one after another.

## Debugging

An exception appears as a row with its message, so `throw new Error("...")` is a way to tell the
user what is missing. The command restarts each time it is opened.

## Publishing in the store

Open a pull request in [zasbar-extensions](https://github.com/samuglz/zasbar-extensions) with your
folder under `extensions/<id>/`; its README explains the rules and the checks that run.
