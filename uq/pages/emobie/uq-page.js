// uq-page 1.1.0
// The small helpers every Settings page's logic.js wrote for itself. Vendor this file unchanged
// into the page's folder (uQ's native/uq-page/README.md) and import it from logic.js:
//
//     .import "uq-page.js" as UqPage
//
// No Qt calls: it runs in Node for tests as it does in the page.
.pragma library

// Whether a `ctx.command.run` answer says the person closed the password prompt (or cancelled
// the command). Not a failure: show nothing, change nothing.
function isCancelled(result) {
    return !!result && result.cancelled === true;
}

// A plain object: not null, not a list.
function isObject(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value);
}

// "1 file" or "3 files": `one` when n is exactly 1, else `many`, after the number.
function plural(n, one, many) {
    return n + " " + (n === 1 ? one : many);
}

// Text that is safe to show in a row: anything becomes a string (null and undefined become
// ""), control characters become spaces, and what is longer than `limit` characters (200 when
// not given) is cut to fit with "…" at the end.
function clip(value, limit) {
    var text = typeof value === "string" ? value : (value === null || value === undefined ? "" : String(value));
    text = text.replace(/[\u0000-\u001f\u007f]/g, " ");
    var max = limit > 0 ? limit : 200;
    return text.length > max ? text.slice(0, max - 1) + "…" : text;
}

// The notes shown under rows (key: text), with `key` set to `note`, or taken out when `note`
// is null or undefined. A new object every time, so a `property var notes` binding updates.
function withNote(notes, key, note) {
    var next = {};
    for (var k in notes)
        if (Object.prototype.hasOwnProperty.call(notes, k))
            next[k] = notes[k];
    if (note === null || note === undefined)
        delete next[key];
    else
        next[key] = note;
    return next;
}

// Whether two setting values are the same: as text, so 2 and "2" are; lists and objects by what
// they hold; null, undefined and "" all mean "not set".
function same(a, b) {
    function text(v) {
        if (v === null || v === undefined)
            return "";
        return typeof v === "object" ? JSON.stringify(v) : String(v);
    }
    return text(a) === text(b);
}

// A default in words, for "Changed from the default (Off)". A switch some apps keep as text
// ("true", "off") reads the same.
function defaultWords(value) {
    if (value === true || value === "true" || value === "on")
        return "On";
    if (value === false || value === "false" || value === "off")
        return "Off";
    if (value === null || value === undefined || value === "")
        return "Not set";
    if (Array.isArray(value))
        return value.length ? clip(value.join(", "), 80) : "None";
    return isObject(value) ? "" : clip(value, 80);
}

// A page's `changedSettings` (docs/settings-pages.md, "Marking changed settings"): {row's
// settingId: what the default is} for each of `rows` whose value isn't its default. `rows` is a
// list of {id, value, default, words}; `words` (optional) is the default as the page's control
// names it. A row with no default (undefined) is never marked.
function changedSettings(rows) {
    var out = {};
    for (var i = 0; i < (rows ? rows.length : 0); i++) {
        var r = rows[i];
        if (r && r.id && r["default"] !== undefined && r.value !== undefined && !same(r.value, r["default"]))
            out[r.id] = r.words !== undefined ? String(r.words) : defaultWords(r["default"]);
    }
    return out;
}

// The same from what `config show --json` prints: `settings` is its list of {key, value,
// default}, with rows named by their key. `words` (optional) names the choices of the rows that
// have them: {key: [values, labels]}.
function changedFrom(settings, words) {
    var list = Array.isArray(settings) ? settings.filter(isObject) : [];
    return changedSettings(list.map(function (s) {
        var names = words && words[s.key], row = { id: s.key, value: s.value, "default": s["default"] };
        for (var i = 0; names && i < names[0].length; i++)
            if (same(names[0][i], s["default"]))
                row.words = names[1][i];
        return row;
    }));
}

// `values` and `defaults`, two plain {key: value} objects, as that list.
function asSettings(values, defaults) {
    return isObject(values) && isObject(defaults) ? Object.keys(defaults).map(function (k) {
        return { key: k, value: values[k], "default": defaults[k] };
    }) : [];
}

// The default of `key` in the same list as `config set` takes it ("" for not set), or null when
// it isn't there.
function defaultArg(settings, key) {
    var list = Array.isArray(settings) ? settings.filter(isObject) : [];
    for (var i = 0; i < list.length; i++) {
        var d = list[i]["default"];
        if (list[i].key === key && d !== undefined)
            return d === null ? "" : Array.isArray(d) ? d.join(",") : String(d);
    }
    return null;
}
