#include "manifest.h"
#include <string.h>

typedef enum {
    KEY_NAME,
    KEY_VERSION,
    KEY_EXECUTABLE,
    KEY_UNSAFE,
    KEY_WINDOWED,
    KEY_MACOS,
    KEY_OPTIONS,
    KEY_ALLOW,
    KEY_EFFECTS,
    KEY_DEPENDENCIES,
    KEY_PINS,
    KEY_MEMBERS,
    KEY_COUNT
} Key;
static const char *const keys[] = {[KEY_NAME] = "name",
                                   [KEY_VERSION] = "version",
                                   [KEY_EXECUTABLE] = "executable",
                                   [KEY_UNSAFE] = "unsafe",
                                   [KEY_WINDOWED] = "windowed",
                                   [KEY_MACOS] = "macos",
                                   [KEY_OPTIONS] = "options",
                                   [KEY_ALLOW] = "allow_unsafe",
                                   [KEY_EFFECTS] = "allow_effects",
                                   [KEY_DEPENDENCIES] = "dependencies",
                                   [KEY_PINS] = "pins",
                                   [KEY_MEMBERS] = "members"};

static const char wrong_name[] =
    "a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase letter, then "
    "lowercase letters, digits and `_`, 32 at most, and no device of Windows, as `aux`";
static const char of_workspace[] =
    "a workspace lists this package, and has this key for all it lists, in `workspace.hype`";
static const char unsupported[] = "the compiler does not check this yet";
static const char need_source[] = "expected where the package is, as `(path: \"../std\")`";
static const char need_options[] =
    "expected a named tuple of options, as `(audio: false, tracks_max: 8_usize)`";
static const char need_deps[] =
    "expected a named tuple of dependencies, as `(std: (path: \"../std\"))`";
static const char need_effects[] =
    "expected a named tuple of effects, each with the packages that may use it, as "
    "`(Fs: [\"mona.toml\"])`";

static void issue(Syntax *s, Span at, const char *text) {
    diagnose(s, (Problem){.span = at, .text = text});
}
static void wrong(Syntax *s, const Node *value, const char *text) {
    if (value->kind != N_ERROR) {
        issue(s, span_of(value), text);
    }
}
static const char *string_value(Syntax *s, const Node *value) {
    if (value->kind == N_STR) {
        const Node *piece = child(value, R_PIECES);
        if (!piece) {
            return "";
        }
        if (piece->kind == N_STR_TEXT && !piece->next) {
            const Span at = span_of(piece);
            for (size_t i = 0; i < s->problem_count; i++) {
                const uint32_t start = s->problems[i].span.start;
                // Of an escape that is none the lexer told.
                if (start >= at.start && start < at.end) {
                    return NULL;
                }
            }
            Buffer read = {.arena = s->arena};
            decode_piece(s, piece->first, &read);
            // No name and no path has a zero, which would end the text here.
            for (size_t i = 0; i < read.length; i++) {
                if (!read.data[i]) {
                    read.data[i] = '?';
                }
            }
            return copy_text(s->arena, (Text){.data = read.data, .length = read.length});
        }
    }
    wrong(s, value, "expected a string with no substitution");
    return NULL;
}
static char lower(char c) {
    return c >= 'A' && c <= 'Z' ? (char)(c - 'A' + 'a') : c;
}
static bool device(const char *name, size_t n) {
    if (n != 3 && n != 4) {
        return false;
    }
    const char prefix[] = {lower(name[0]), lower(name[1]), lower(name[2]), 0};
    if (n == 4) {
        return name[3] >= '0' && name[3] <= '9' &&
               (!strcmp(prefix, "com") || !strcmp(prefix, "lpt"));
    }
    return !strcmp(prefix, "con") || !strcmp(prefix, "prn") || !strcmp(prefix, "aux") ||
           !strcmp(prefix, "nul");
}
static bool part(const char *name, size_t n) {
    if (n == 0 || n > 32 || name[0] < 'a' || name[0] > 'z' || device(name, n)) {
        return false;
    }
    for (size_t i = 1; i < n; i++) {
        const char c = name[i];
        if ((c < 'a' || c > 'z') && (c < '0' || c > '9') && c != '_') {
            return false;
        }
    }
    return true;
}
static bool package_name(const char *name) {
    const char *dot = strchr(name, '.');
    return dot && part(name, (size_t)(dot - name)) && part(dot + 1, strlen(dot + 1));
}
static bool version(const char *text) {
    for (int nth = 0; nth < 3; nth++) {
        const size_t len = strspn(text, "0123456789");
        if (!len || (len > 1 && *text == '0')) {
            return false;
        }
        uint64_t value = 0;
        for (size_t i = 0; i < len; i++) {
            value = value * 10 + (uint64_t)(text[i] - '0');
            if (value > UINT32_MAX) {
                return false;
            }
        }
        text += len;
        if (*text != (nth < 2 ? '.' : 0)) {
            return false;
        }
        text += nth < 2;
    }
    return true;
}
static uint16_t macos_version(Text text) {
    uint32_t number = 0;
    for (size_t i = 0; i < text.length; ++i) {
        const char digit = text.data[i];
        if (digit < '0' || digit > '9') {
            return 0;
        }
        number = number * 10 + (uint32_t)(digit - '0');
        if (number > UINT16_MAX) {
            return 0;
        }
    }
    return number > MACOS_MIN ? (uint16_t)number : 0;
}
static bool portable(const char *path) {
    if (!strcmp(path, ".")) {
        return true;
    }
    for (const char *start = path;;) {
        const size_t len = strcspn(start, "/");
        if (!len || start[len - 1] == '.' || start[len - 1] == ' ') {
            return false;
        }
        size_t stem = len;
        for (size_t i = 0; i < len; i++) {
            const char c = start[i];
            if (c < ' ' || (unsigned char)c >= 127 || strchr("\\:*?\"<>|", c)) {
                return false;
            }
            if (c == '.' && stem == len) {
                stem = i;
            }
        }
        while (stem && start[stem - 1] == ' ') {
            --stem;
        }
        if (device(start, stem)) {
            return false;
        }
        if (!start[len]) {
            return true;
        }
        start += len + 1;
    }
}
static bool conflicts(const Entry *members, const char *path) {
    for (const Entry *m = members; m; m = m->next) {
        bool differs = false;
        for (size_t i = 0;; i++) {
            const char a = m->name[i], b = path[i];
            if ((a == '/' || !a) && (b == '/' || !b) && (differs || (!a && !b))) {
                return true;
            }
            if (!a || !b || lower(a) != lower(b)) {
                break;
            }
            if (a != b) {
                differs = true;
            }
        }
    }
    return false;
}
const Entry *entry_find(const Entry *entries, const char *name) {
    for (const Entry *e = entries; e; e = e->next) {
        if (!strcmp(e->name, name)) {
            return e;
        }
    }
    return NULL;
}
static Entry **push(Syntax *s, Entry **tail, const char *name, const Node *value) {
    Entry *entry = NEW(s->arena, Entry, 1);
    *entry = (Entry){.name = name, .value = value, .next = NULL};
    *tail = entry;
    return &entry->next;
}
static Entry *array(Syntax *s, const Node *value, Key key) {
    if (value->kind != N_ARRAY) {
        wrong(s, value,
              key == KEY_MEMBERS ? "expected an array of folders, as `[\"game\", \"library/std\"]`"
                                 : "expected an array of packages' names, as `[\"hype.std\"]`");
        return NULL;
    }
    Entry *entries = NULL;
    Entry **tail = &entries;
    for (const Node *it = child(value, R_ITEMS); it; it = it->next) {
        const char *text = string_value(s, it);
        if (!text) {
            continue;
        }
        if (key == KEY_MEMBERS) {
            if (!portable(text)) {
                wrong(s, it,
                      "a member is a folder in the workspace's own, as `\"library/std\"`, by a "
                      "name that every system takes, or `\".\"` for that one");
                continue;
            }
            if (conflicts(entries, text)) {
                wrong(s, it,
                      "this member is listed already, or differs from one by its capitals alone");
                continue;
            }
        } else {
            if (!package_name(text)) {
                wrong(s, it, wrong_name);
                continue;
            }
            if (entry_find(entries, text)) {
                wrong(s, it, "this package is listed twice");
                continue;
            }
        }
        tail = push(s, tail, text, it);
    }
    return entries;
}
static const Node *tuple(Syntax *s, const Node *value, const char *expected) {
    if (value->kind == N_TUPLE) {
        return child(value, R_FIELDS);
    }
    if (value->kind != N_UNIT) {
        wrong(s, value, expected);
    }
    return NULL;
}
const EffectList *effect_list(const Manifest *manifest, const char *name) {
    for (const EffectList *list = manifest->effects; list; list = list->next) {
        if (!strcmp(list->name, name)) {
            return list;
        }
    }
    return NULL;
}
static void effect_lists(Manifest *m, const Node *value) {
    Syntax *s = &m->syntax;
    m->effects_span = span_of(value);
    EffectList **tail = &m->effects;
    for (const Node *it = tuple(s, value, need_effects); it; it = it->next) {
        if (it->kind != N_LABELED) {
            wrong(s, it, need_effects);
            break;
        }
        const char *name = token_text(s, it->first);
        if (effect_list(m, name)) {
            issue(s, it->first->span, "this effect is listed twice");
            break;
        }
        const Node *packages = required(it, R_VALUE);
        *tail = NEW(s->arena, EffectList, 1);
        **tail = (EffectList){
            .name = name, .at = span_of(packages), .packages = array(s, packages, KEY_EFFECTS)};
        tail = &(*tail)->next;
    }
}
static Entry *options(Syntax *s, const Node *value) {
    Entry *entries = NULL;
    Entry **tail = &entries;
    for (const Node *it = tuple(s, value, need_options); it; it = it->next) {
        if (it->kind != N_LABELED) {
            wrong(s, it, need_options);
            break;
        }
        const char *name = token_text(s, it->first);
        if (entry_find(entries, name)) {
            issue(s, it->first->span, "this option is named twice");
            break;
        }
        const Node *v = required(it, R_VALUE);
        const Node *num =
            v->kind == N_UNARY && tag_of(v, R_OP) == V_NEG ? required(v, R_OPERAND) : v;
        if (num->kind != N_INT && num->kind != N_FLOAT && v->kind != N_TRUE && v->kind != N_FALSE) {
            wrong(s, v, "expected `true`, `false` or a number, as `8_usize`");
            break;
        }
        tail = push(s, tail, name, it);
    }
    return entries;
}
static const Dependency *find_dependency(const Manifest *m, const char *name) {
    for (const Dependency *d = m->dependencies; d; d = d->next) {
        if (!strcmp(d->name, name)) {
            return d;
        }
    }
    return NULL;
}
static const char *source(Syntax *s, const Node *v, Standing standing, Dependency *dep) {
    bool has_options = false;
    const Node *source_field = NULL;
    size_t count = 0;
    for (const Node *f = v->kind == N_TUPLE ? child(v, R_FIELDS) : NULL; f; f = f->next) {
        if (f->kind != N_LABELED) {
            wrong(s, v, need_source);
            return NULL;
        }
        if (!has_options && equals(spelling(s, f->first), "options")) {
            if (standing == MEMBER) {
                issue(s, f->first->span, of_workspace);
                return NULL;
            }
            dep->options = options(s, required(f, R_VALUE));
            has_options = true;
        } else {
            if (!source_field) {
                source_field = f;
            }
            count++;
        }
    }
    if (source_field) {
        const Text key = spelling(s, source_field->first);
        if (count == 1 && equals(key, "path")) {
            return string_value(s, required(source_field, R_VALUE));
        }
        if (equals(key, "git")) {
            wrong(s, v, unsupported);
            return NULL;
        }
    }
    wrong(s, v, need_source);
    return NULL;
}
static void dependencies(Manifest *m, const Node *value, Standing standing,
                         const Manifest *workspace) {
    Syntax *s = &m->syntax;
    Dependency **tail = &m->dependencies;
    for (const Node *f = tuple(s, value, need_deps); f; f = f->next) {
        if (f->kind != N_LABELED) {
            wrong(s, f, need_deps);
            break;
        }
        const char *name = token_text(s, f->first);
        if (!strcmp(name, "core")) {
            issue(s, f->first->span,
                  "every package has `core` with no entry, and no other dependency is named so");
            break;
        }
        if (find_dependency(m, name)) {
            issue(s, f->first->span, "this dependency is named twice");
            break;
        }
        const Node *v = required(f, R_VALUE);
        const Dependency *shared = workspace ? find_dependency(workspace, name) : NULL;
        Dependency *d = NEW(s->arena, Dependency, 1);
        *d = (Dependency){.name = name, .at = f->first->span};
        if (standing != WORKSPACE && v->kind == N_NAME &&
            equals(spelling(s, v->first), "workspace")) {
            if (standing == PACKAGE) {
                wrong(s, v,
                      "no workspace lists this package, so it has no dependency to take from one");
                break;
            }
            if (!shared) {
                if (workspace) {
                    issue(s, f->first->span, "the workspace has no dependency of this name");
                }
                break;
            }
            d->shared = true;
            d->path = shared->path;
            d->options = shared->options;
        } else {
            if (shared) {
                wrong(s, v,
                      "the workspace has a dependency of this name, which is taken by `workspace`");
                break;
            }
            d->path = source(s, v, standing, d);
            if (!d->path) {
                break;
            }
        }
        *tail = d;
        tail = &d->next;
    }
}
bool manifest_valid(const Manifest *manifest) {
    return !manifest->missing && !manifest->syntax.error_count;
}

bool unsafe_refused(const Manifest *manifest) {
    // An invalid manifest has no name or policy. Its own error refuses the build.
    return manifest->name && !manifest->unsafe_code;
}

bool read_manifest(Manifest *m, Standing standing, const Manifest *workspace) {
    Syntax *s = &m->syntax;
    const Node *root = parse(s, MANIFEST);
    const bool parsed = !s->problem_count;
    const bool ws = standing == WORKSPACE;
    const Node *entries[KEY_COUNT] = {0};
    for (const Node *it = child(root, R_ENTRIES); it; it = it->next) {
        if (it->kind != N_ENTRY) {
            continue;
        }
        const Text name = spelling(s, it->first);
        Key key = KEY_NAME;
        while (key < KEY_COUNT && !equals(name, keys[key])) {
            ++key;
        }
        if (key == KEY_COUNT || (ws ? key < KEY_ALLOW : key == KEY_MEMBERS)) {
            issue(s, it->first->span,
                  ws ? "a workspace has no key of this name"
                     : "a manifest has no key of this name");
        } else if (entries[key]) {
            issue(s, it->first->span, "this key is set twice");
        } else {
            entries[key] = it;
        }
    }
    if (parsed && !entries[ws ? KEY_MEMBERS : KEY_NAME]) {
        m->missing =
            ws ? "a workspace lists its packages, as `members = [\"game\", \"library/std\"]`"
               : "a manifest states its package's name, as `name = \"mona.game\"`";
    }
    for (Key k = KEY_NAME; k < KEY_COUNT; ++k) {
        if (!entries[k]) {
            continue;
        }
        const Node *v = required(entries[k], R_VALUE);
        switch (k) {
        case KEY_NAME:
            m->name = string_value(s, v);
            m->name_span = span_of(v);
            if (m->name && !package_name(m->name)) {
                wrong(s, v, wrong_name);
            }
            break;
        case KEY_VERSION: {
            const char *text = string_value(s, v);
            if (text && !version(text)) {
                wrong(s, v, "expected a version of three numbers, as `\"1.4.0\"`");
            }
            break;
        }
        case KEY_EXECUTABLE:
            m->executable = string_value(s, v);
            m->executable_span = span_of(v);
            if (m->executable && !part(m->executable, strlen(m->executable))) {
                wrong(s, v,
                      "an executable is named as `\"game\"`: a lowercase letter, then lowercase "
                      "letters, digits and `_`, 32 at most, and no device of Windows, as `aux`");
            }
            break;
        case KEY_UNSAFE:
        case KEY_WINDOWED:
            if (v->kind != N_TRUE && v->kind != N_FALSE) {
                wrong(s, v, "expected `true` or `false`");
            } else if (k == KEY_UNSAFE) {
                m->unsafe_code = v->kind == N_TRUE;
            } else {
                m->windowed = v->kind == N_TRUE;
            }
            break;
        case KEY_MACOS:
            m->macos = macos_version(span_text(s, span_of(v)));
            if (!m->macos) {
                wrong(s, v,
                      "expected a version of macOS from 13 on, as `26`: each program needs 12");
            }
            break;
        case KEY_OPTIONS:
            m->options = options(s, v);
            break;
        case KEY_ALLOW:
        case KEY_EFFECTS:
            if (standing == MEMBER) {
                issue(s, entries[k]->first->span, of_workspace);
                break;
            }
            if (k == KEY_EFFECTS) {
                effect_lists(m, v);
            } else {
                m->allowed = array(s, v, k);
                m->allow_span = span_of(v);
            }
            break;
        case KEY_DEPENDENCIES:
            dependencies(m, v, standing, workspace);
            break;
        case KEY_PINS:
            issue(s, entries[k]->first->span, standing == MEMBER ? of_workspace : unsupported);
            break;
        case KEY_MEMBERS:
            m->members = array(s, v, k);
            break;
        case KEY_COUNT:
            break;
        }
    }
    if (!manifest_valid(m)) {
        // A file with syntax errors stops checking the program. A well-formed
        // manifest with invalid entries contributes no package settings.
        *m = (Manifest){.syntax = *s, .missing = m->missing, .parse_failed = !parsed};
        return false;
    }
    return true;
}
