// uq-page 1.0.0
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
