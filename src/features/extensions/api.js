// El módulo "zasbar" que importa una extensión. Todo lo que puede hacer está aquí.
const send = globalThis.__send;
delete globalThis.__send;
export const preferences = Object.freeze(globalThis.__preferences);
delete globalThis.__preferences;
export const language = globalThis.__language;
const texts = globalThis.__texts;
delete globalThis.__language;
delete globalThis.__texts;

// La traducción de la extensión, o el mismo texto, con sus huecos {nombre} rellenos.
export const t = (text, values = {}) =>
    String(Object.hasOwn(texts, text) ? texts[text] : text)
        .replace(/\{(\w+)\}/g, (hole, name) => Object.hasOwn(values, name) ? String(values[name]) : hole);

// La sesión iniciada con el proveedor del manifiesto.
export const oauth = Object.freeze({ token: globalThis.__token ?? undefined });
delete globalThis.__token;

// Lo que Zasbar recuerda de antes, y los cambios que hay que contarle.
const stored = globalThis.__memory;
delete globalThis.__memory;
const made = [];
export const memory = Object.freeze({
    set(name, value, options = {}) {
        const minutes = Math.max(0, Math.floor(Number(options.minutes) || 0));
        stored[name] = [String(value), Date.now() + Math.min(minutes || 15, 60) * 60000];
        made.push({ name: String(name), value: String(value), minutes });
    },
    get: name => Object.hasOwn(stored, name) && stored[name][1] > Date.now() ? stored[name][0] : undefined,
    remove(name) {
        delete stored[name];
        made.push({ name: String(name), value: null });
    },
});
export const changes = () => JSON.stringify(made.splice(0));

// Bytes al azar de Windows, válidos para contraseñas; Math.random no lo es.
const bytes = globalThis.__random;
delete globalThis.__random;
export const random = count => bytes(Math.min(Math.max(Math.trunc(Number(count)) || 0, 0), 1024));

// Ejecuta un programa declarado en el manifiesto.
const launch = globalThis.__run;
delete globalThis.__run;
export async function run(name, args = [], options = {}) {
    const env = Object.entries(options.env || {}).map(([key, value]) => [key, String(value)]);
    const [code, stdout, stderr] = launch(String(name), args.map(String), env, String(options.input ?? ""));
    return { code: Number(code), stdout, stderr };
}

export const list = items => ({ type: "list", items });
export const open = url => ({ type: "open", url: String(url) });
export const copy = (text, options = {}) => ({ type: "copy", text: String(text), secret: Boolean(options.secret) });
export const action = (title, run, options = {}) =>
    ({ type: "run", title: String(title), run, confirm: options.confirm, danger: Boolean(options.danger) });

export const detail = ({ title, markdown, actions } = {}) =>
    ({ type: "detail", title: title && String(title), markdown: String(markdown ?? ""), actions });
export const form = ({ title, fields, submit, submitTitle } = {}) =>
    ({ type: "form", title: title && String(title), fields: fields ?? [], submit, submitTitle });
const field = type => (name, title, options = {}) => ({ ...options, type, name, title });
const choice = type => (name, title, choices, options = {}) => ({ ...options, type, name, title, options: choices });
export const text = field("text");
export const textarea = field("textarea");
export const password = field("password");
export const toggle = field("toggle");
export const date = field("date");
export const select = choice("select");
export const multiselect = choice("multiselect");

// Las vistas abiertas, con sus funciones: fuera del proceso solo viajan datos y números.
// `producer` es quien la hizo y se vuelve a llamar para refrescarla.
const MAX_VIEWS = 8;
let stack = [];
let lastId = 0;

const isView = value => value !== null && typeof value === "object" && ["list", "detail", "form"].includes(value.type);

// La entrada de la pila y lo que se manda de ella.
function open_view(result, producer, id = ++lastId) {
    const entry = { id, producer, kind: result && result.type, handlers: [], submit: result && result.submit };
    const json = JSON.stringify(result, (key, value) =>
        value && value.type === "run" && typeof value.run === "function"
            ? { ...value, id: entry.handlers.push(value.run) - 1, run: undefined }
            : value);
    const view = JSON.parse(json ?? "null");
    if (view && typeof view === "object") view.id = id;
    return [entry, view];
}

const reply = view => JSON.stringify({ depth: stack.length, view });

// Lo que había por encima de esa vista se da por cerrado.
function top_is(id) {
    const at = stack.findIndex(entry => entry.id === id);
    if (at < 0) throw new Error("That view is no longer available");
    stack.length = at + 1;
    return stack[at];
}

// Vuelve a pedir la de arriba, con el mismo número. Un formulario no se toca.
async function refresh() {
    const top = stack[stack.length - 1];
    if (!top || !top.producer || top.kind === "form") return reply(null);
    const [entry, view] = open_view(await top.producer(), top.producer, top.id);
    stack[stack.length - 1] = entry;
    return reply(view);
}

globalThis.fetch = async (url, options = {}) => {
    const headers = Object.entries(options.headers || {}).map(([name, value]) => [name, String(value)]);
    const [status, body] = send(String(options.method || "GET").toUpperCase(), String(url), headers,
        options.body === undefined ? "" : String(options.body));
    return {
        status: Number(status),
        ok: Number(status) >= 200 && Number(status) < 300,
        text: async () => body,
        json: async () => JSON.parse(body),
    };
};

export async function start(extension, command, query) {
    if (typeof extension[command] !== "function") throw new Error("Missing command: " + command);
    const producer = () => extension[command](query);
    const [entry, view] = open_view(await producer(), producer);
    stack = [entry];
    return reply(view);
}

export async function act(view, id) {
    const handler = top_is(view).handlers[id];
    if (!handler) throw new Error("That action is no longer available");
    const result = await handler();
    if (!isView(result)) return refresh();
    if (stack.length >= MAX_VIEWS) throw new Error("Too many views open");
    const [entry, data] = open_view(result, handler);
    stack.push(entry);
    return reply(data);
}

export async function submit(view, values) {
    const top = top_is(view);
    if (typeof top.submit !== "function") throw new Error("That form is no longer available");
    const result = await top.submit(JSON.parse(values));
    if (!isView(result)) {
        stack.pop();
        return refresh();
    }
    // Lo que devuelve un envío no tiene `producer`: refrescarlo sería enviar otra vez.
    const [entry, data] = open_view(result, null);
    stack[stack.length - 1] = entry;
    return reply(data);
}
