#include "manifest.h"
#include "base/arena.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/lexer.h"
#include "syntax/node.h"
#include "syntax/number_text.h"
#include "syntax/parser.h"
#include "syntax/token.h"
#include "target/platform.h"
#include <string.h>

// Those of a package alone, those that a workspace has too, and that of a workspace alone.
typedef enum {
    PART_NAME,
    PART_VERSION,
    PART_EXECUTABLE,
    PART_UNSAFE,
    PART_WINDOWED,
    PART_MACOS,
    PART_FILES,
    PART_OPTIONS,
    PART_DEPENDENCIES,
    PART_SET_OPTIONS,
    PART_PINS,
    PART_ALLOW,
    PART_EFFECTS,
    PART_MEMBERS,
    PART_COUNT
} Part;
static const char *const parts[] = {[PART_NAME] = "name",
                                    [PART_VERSION] = "version",
                                    [PART_EXECUTABLE] = "executable",
                                    [PART_UNSAFE] = "has_unsafe",
                                    [PART_WINDOWED] = "windowed",
                                    [PART_MACOS] = "macos",
                                    [PART_FILES] = "files",
                                    [PART_OPTIONS] = "options",
                                    [PART_DEPENDENCIES] = "dependencies",
                                    [PART_SET_OPTIONS] = "set_options",
                                    [PART_PINS] = "pins",
                                    [PART_ALLOW] = "allow_unsafe",
                                    [PART_EFFECTS] = "allow_effects",
                                    [PART_MEMBERS] = "members"};

static const char need_package[] = "a package states its name, as `Package(name: \"mona.game\")`";
static const char need_workspace[] =
    "a workspace lists its packages, as `Workspace(members: (game: \"game\"))`";
static const char need_field[] =
    "expected a field with its name before it, as `version: \"1.4.0\"`";
static const char need_source[] = "expected where the package is, as `Path(\"../std\")`";
static const char need_options[] =
    "expected options by their names, as `(audio: false, tracks_max: 8_usize)`";
static const char need_set_options[] =
    "expected dependencies by their names, each with its options, as `(json: (comments: true))`";
static const char need_deps[] =
    "expected dependencies by their names, as `(json: Path(\"../json\"))`";
static const char need_effects[] =
    "expected effects by their names, each with the packages that may use it, as "
    "`(Fs: [\"mona.toml\"])`";
static const char need_files[] =
    "expected an array of files, as `[File(target: \"x86_64-linux\", name: \"libsqlite3.so\", "
    "url: \"https://example.org/libsqlite3.so\", hash: \"sha256:…\")]`";
static const char need_file[] =
    "a file is written as `File(target: \"x86_64-linux\", name: \"libsqlite3.so\", "
    "url: \"https://example.org/libsqlite3.so\", hash: \"sha256:…\")`";
static const char need_members[] =
    "expected folders by their names, as `(game: \"game\", std: \"library/std\")`";
static const char wrong_name[] =
    "a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase letter, then "
    "lowercase letters, digits and `_`, 32 at most, and no device of Windows, as `aux`";
static const char unsupported[] = "`bootstrap-c` takes neither `Git` nor `pins`, which `hype` does";

static void issue(Syntax *s, Span at, const char *text) {
    diagnose(s, (Problem){.span = at, .text = text});
}
static void wrong(Syntax *s, const Node *value, const char *text) {
    issue(s, span_of(value), text);
}
// The text of a string on one line that is text alone.
static const char *string_value(Syntax *s, const Node *value) {
    if (value->kind == N_STR && value->first->kind == T_STR_START) {
        const Node *piece = child(value, R_PIECES);
        if (!piece) {
            return "";
        }
        if (piece->kind == N_STR_TEXT && !piece->next) {
            Buffer read = {.arena = s->arena};
            decode_piece(s, piece->first, &read);
            // Nothing that is read has a zero, which would end the text here, or what stands for
            // it.
            for (size_t i = 0; i < read.length; i++) {
                if (!read.data[i]) {
                    read.data[i] = 1;
                }
            }
            return copy_text(s->arena, (Text){.data = read.data, .length = read.length});
        }
    }
    wrong(s, value, "expected a string on one line, with no substitution");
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
static bool part_of_name(const char *name, size_t n) {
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
    return dot && part_of_name(name, (size_t)(dot - name)) &&
           part_of_name(dot + 1, strlen(dot + 1));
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
static uint16_t macos_version(const Syntax *s, const Node *value) {
    if (value->kind != N_INT) {
        return 0;
    }
    const NumberText number = scan_number(spelling(s, value->first));
    uint64_t whole = 0;
    const bool is_one =
        !number.suffix.length && whole_number(number, UINT16_MAX, &whole) && whole > MACOS_MIN;
    return is_one ? (uint16_t)whole : 0;
}
// Whether every system takes a file or a folder of this name.
static bool portable(const char *name, size_t len) {
    if (!len || name[len - 1] == '.' || name[len - 1] == ' ') {
        return false;
    }
    size_t stem = len;
    for (size_t i = 0; i < len; i++) {
        const char c = name[i];
        if (c < ' ' || (unsigned char)c >= 127 || strchr("\\:*?\"<>|", c)) {
            return false;
        }
        if (c == '.' && stem == len) {
            stem = i;
        }
    }
    while (stem && name[stem - 1] == ' ') {
        --stem;
    }
    return !device(name, stem);
}
// Whether `path` is names with a `/` between them, so that it stays in the folder it is read from,
// and every system takes it.
static bool inward(const char *path) {
    if (strstr(path, "${")) {
        return false;
    }
    for (const char *start = path;;) {
        const size_t len = strcspn(start, "/");
        if (!portable(start, len)) {
            return false;
        }
        if (!start[len]) {
            return true;
        }
        start += len + 1;
    }
}
// Whether `path` is one of `folders`, or the way there differs from that to one by its capitals
// alone.
static bool conflicts(const Entry *folders, const char *path) {
    for (const Entry *m = folders; m; m = m->next) {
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
// The folder that `path` leads to in the tree that it starts at the root of, which is the empty
// path. `NULL` where it leaves the tree.
static const char *within(Arena *arena, const char *path) {
    if (*path == '/' || strpbrk(path, "\\:")) {
        return NULL;
    }
    char *whole = NEW(arena, char, strlen(path) + 1);
    size_t end = 0;
    for (const char *start = path; *start;) {
        const size_t len = strcspn(start, "/");
        if (len == 2 && start[0] == '.' && start[1] == '.') {
            if (!end) {
                return NULL;
            }
            while (end && whole[end - 1] != '/') {
                end--;
            }
            end -= end ? 1 : 0;
        } else if (len && !(len == 1 && *start == '.')) {
            if (end) {
                whole[end++] = '/';
            }
            memcpy(whole + end, start, len);
            end += len;
        }
        start += len;
        start += *start ? 1 : 0;
    }
    whole[end] = 0;
    return whole;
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

// What stands in the brackets of `value` where that is the name `name` with some: `Path("../std")`.
static bool called(const Syntax *s, const Node *value, const char *name, const Node **args) {
    if (value->kind != N_CALL || child(value, R_EFFECTS)) {
        return false;
    }
    const Node *callee = required(value, R_CALLEE);
    if (callee->kind != N_NAME || !equals(spelling(s, callee->first), name)) {
        return false;
    }
    *args = child(value, R_ARGS);
    return true;
}
static bool is_name(const Syntax *s, const Node *value, const char *name) {
    return value->kind == N_NAME && equals(spelling(s, value->first), name);
}
// The fields of a list whose names the file chooses.
static const Node *listed(Syntax *s, const Node *value, const char *expected) {
    if (value->kind == N_TUPLE) {
        return child(value, R_FIELDS);
    }
    if (value->kind != N_UNIT) {
        wrong(s, value, expected);
    }
    return NULL;
}
static const char *field_name(Syntax *s, const Node *field, const char *expected) {
    if (field->kind != N_LABELED) {
        wrong(s, field, expected);
        return NULL;
    }
    return token_text(s, token_of(field, R_NAME));
}
// The names of such a list, each with its field.
typedef struct {
    Entry *first, *last;
} Names;
// The name of `field`, or `NULL` where it has none or one that stands before it.
static const char *new_name(Syntax *s, Names *names, const Node *field, const char *expected) {
    const char *name = field_name(s, field, expected);
    if (!name) {
        return NULL;
    }
    if (entry_find(names->first, name)) {
        issue(s, token_of(field, R_NAME)->span, "this name stands here twice");
        return NULL;
    }
    Entry *made = NULL;
    push(s, &made, name, field);
    if (names->last) {
        names->last->next = made;
    } else {
        names->first = made;
    }
    names->last = made;
    return name;
}
static const struct {
    const char *name, *label;
} libraries[LIBRARY_COUNT] = {
    [LIBRARY_CORE] = {.name = "hype.core", .label = "core"},
    [LIBRARY_STD] = {.name = "hype.std", .label = "std"},
};
Library library_named(const char *name) {
    Library which = LIBRARY_CORE;
    while (which < LIBRARY_COUNT && strcmp(name, libraries[which].name) != 0) {
        ++which;
    }
    return which < LIBRARY_COUNT ? which : LIBRARY_NONE;
}
Library library_labelled(Text label) {
    Library which = LIBRARY_CORE;
    while (which < LIBRARY_COUNT && !equals(label, libraries[which].label)) {
        ++which;
    }
    return which < LIBRARY_COUNT ? which : LIBRARY_NONE;
}
const char *library_name(Library library) {
    return libraries[library].name;
}
const char *library_label(Library library) {
    return libraries[library].label;
}
static Entry *packages(Syntax *s, const Node *value) {
    if (value->kind != N_ARRAY) {
        wrong(s, value, "expected an array of packages' names, as `[\"mona.sqlite\"]`");
        return NULL;
    }
    Entry *entries = NULL;
    Entry **tail = &entries;
    for (const Node *it = child(value, R_ITEMS); it; it = it->next) {
        const char *text = string_value(s, it);
        if (!text) {
            continue;
        }
        if (!package_name(text)) {
            wrong(s, it, wrong_name);
        } else if (library_named(text) != LIBRARY_NONE) {
            wrong(s, it, "this package comes with the compiler, and needs no grant");
        } else if (entry_find(entries, text)) {
            wrong(s, it, "this package is listed twice");
        } else {
            tail = push(s, tail, text, it);
        }
    }
    return entries;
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
    Names names = {0};
    for (const Node *it = listed(s, value, need_effects); it; it = it->next) {
        const char *name = new_name(s, &names, it, need_effects);
        if (!name) {
            continue;
        }
        const Node *of = required(it, R_VALUE);
        *tail = NEW(s->arena, EffectList, 1);
        **tail = (EffectList){.name = name, .at = span_of(of), .packages = packages(s, of)};
        tail = &(*tail)->next;
    }
}
typedef enum { FILE_TARGET, FILE_NAME, FILE_URL, FILE_HASH, FILE_PART_COUNT } FilePart;
static const char *const file_parts[] = {
    [FILE_TARGET] = "target", [FILE_NAME] = "name", [FILE_URL] = "url", [FILE_HASH] = "hash"};
static const char *const need_file_parts[] = {
    [FILE_TARGET] = "expected a target: `aarch64` or `x86_64`, and `linux`, `linux-musl`, `macos` "
                    "or `windows`, as `\"x86_64-linux\"`",
    [FILE_NAME] = "expected one name of a file, which every system takes, as `\"libsqlite3.so\"`",
    [FILE_URL] = "expected the address of a file, by `https`, as "
                 "`\"https://example.org/libsqlite3.so\"`",
    [FILE_HASH] = "expected the hash of a file, `sha256:` and 64 digits of base 16 in lower case"};
typedef struct FileEntry FileEntry;
struct FileEntry {
    Target target;
    const char *name;
    Span at;
    FileEntry *next;
};
// Whether it leads to a host by `https` and hides nothing, as no text that names one has a `%`.
static bool https_address(const char *text) {
    static const char scheme[] = "https://";
    if (strncmp(text, scheme, sizeof scheme - 1) != 0) {
        return false;
    }
    const char *start = text + sizeof scheme - 1;
    for (const char *c = start; *c; c++) {
        if (*c <= ' ' || (unsigned char)*c >= 127 || strchr("\"\\<>^`{|}", *c)) {
            return false;
        }
    }
    const size_t len = strcspn(start, "/");
    if (*start == '-' || memchr(start, '%', len)) {
        return false;
    }
    const char *host = start;
    for (const char *c = start; c < start + len; c++) {
        if (*c == '@') {
            host = c + 1;
        }
    }
    return host < start + len && *host != '-' && *host != ':' &&
           !(host[0] == '[' && host[1] == '-');
}
static bool file_hash(const char *text) {
    static const char form[] = "sha256:";
    const char *digits = text + sizeof form - 1;
    return !strncmp(text, form, sizeof form - 1) && strlen(digits) == 64 &&
           strspn(digits, "0123456789abcdef") == 64;
}
// Reads the value of a field of a file, and gives whether it is right.
static bool file_part(Syntax *s, FilePart part, const Node *value, FileEntry *into) {
    enum { NAME_LEN_MAX = 255 };
    const char *text = string_value(s, value);
    if (!text) {
        return false;
    }
    bool is_right = false;
    switch (part) {
    case FILE_TARGET:
        is_right = target_parse(text, &into->target);
        break;
    case FILE_NAME:
        is_right =
            strlen(text) <= NAME_LEN_MAX && !strchr(text, '/') && portable(text, strlen(text));
        into->name = text;
        into->at = span_of(value);
        break;
    case FILE_URL:
        is_right = https_address(text);
        break;
    case FILE_HASH:
        is_right = file_hash(text);
        break;
    case FILE_PART_COUNT:
        break;
    }
    if (!is_right) {
        wrong(s, value, need_file_parts[part]);
    }
    return is_right;
}
static bool read_file_entry(Syntax *s, const Node *value, FileEntry *into) {
    const Node *args = NULL;
    if (!called(s, value, "File", &args)) {
        wrong(s, value, need_file);
        return false;
    }
    bool is_right = true;
    bool has[FILE_PART_COUNT] = {0};
    for (const Node *it = args; it; it = it->next) {
        if (!field_name(s, it, need_field)) {
            continue;
        }
        const Token *name = token_of(it, R_NAME);
        FilePart part = FILE_TARGET;
        while (part < FILE_PART_COUNT && !equals(spelling(s, name), file_parts[part])) {
            ++part;
        }
        if (part == FILE_PART_COUNT) {
            issue(s, name->span, "there is no field of this name");
        } else if (has[part]) {
            issue(s, name->span, "this field is set twice");
        } else {
            has[part] = true;
            is_right = file_part(s, part, required(it, R_VALUE), into) && is_right;
        }
    }
    if (!has[FILE_TARGET] || !has[FILE_NAME] || !has[FILE_URL] || !has[FILE_HASH]) {
        wrong(s, required(value, R_CALLEE), need_file);
        return false;
    }
    return is_right;
}
static bool same_name(const char *a, const char *b) {
    while (*a && lower(*a) == lower(*b)) {
        ++a;
        ++b;
    }
    return !*a && !*b;
}
// Only what is said of them is looked at here: `hype` fetches them.
static void files(Manifest *m, const Node *value) {
    Syntax *s = &m->syntax;
    if (value->kind != N_ARRAY) {
        wrong(s, value, need_files);
        return;
    }
    FileEntry *entries = NULL;
    for (const Node *it = child(value, R_ITEMS); it; it = it->next) {
        FileEntry read = {.next = entries};
        if (!read_file_entry(s, it, &read)) {
            continue;
        }
        const FileEntry *other = entries;
        while (other &&
               !(other->target.arch == read.target.arch && other->target.os == read.target.os &&
                 other->target.libc == read.target.libc && same_name(other->name, read.name))) {
            other = other->next;
        }
        if (other) {
            issue(s, read.at,
                  "this target has a file of this name already, or of one that differs by its "
                  "capitals alone");
            continue;
        }
        if (!m->has_files) {
            m->has_files = true;
            m->file_span = read.at;
        }
        entries = NEW(s->arena, FileEntry, 1);
        *entries = read;
    }
}
static bool option_value(const Node *value) {
    if (value->kind == N_UNARY && tag_of(value, R_OP) == V_NEG) {
        const Node *number = required(value, R_OPERAND);
        // Nothing stands between the sign and the number.
        return (number->kind == N_INT || number->kind == N_FLOAT) &&
               span_of(number).start == span_of(value).start + 1;
    }
    return value->kind == N_INT || value->kind == N_FLOAT || value->kind == N_TRUE ||
           value->kind == N_FALSE;
}
static Entry *options(Syntax *s, const Node *value) {
    Entry *entries = NULL;
    Entry **tail = &entries;
    Names names = {0};
    for (const Node *it = listed(s, value, need_options); it; it = it->next) {
        const char *name = new_name(s, &names, it, need_options);
        if (!name) {
            continue;
        }
        if (!option_value(required(it, R_VALUE))) {
            wrong(s, required(it, R_VALUE), "expected `true`, `false` or a number, as `8_usize`");
        } else {
            tail = push(s, tail, name, it);
        }
    }
    return entries;
}
static Dependency *find_dependency(const Manifest *m, const char *name) {
    for (Dependency *d = m->dependencies; d; d = d->next) {
        if (!strcmp(d->name, name)) {
            return d;
        }
    }
    return NULL;
}
// The folder of a package.
static const char *source(Syntax *s, const Node *value) {
    const Node *args = NULL;
    if (called(s, value, "Path", &args) && args && !args->next && args->kind != N_LABELED) {
        return string_value(s, args);
    }
    wrong(s, value, called(s, value, "Git", &args) ? unsupported : need_source);
    return NULL;
}
static Dependency **add_dependency(Syntax *s, Dependency **tail, Dependency made) {
    *tail = NEW(s->arena, Dependency, 1);
    **tail = made;
    return &(*tail)->next;
}
static Dependency *set_options(Syntax *s, const Node *value) {
    Dependency *set = NULL, **tail = &set;
    Names names = {0};
    for (const Node *it = listed(s, value, need_set_options); it; it = it->next) {
        const char *name = new_name(s, &names, it, need_set_options);
        if (name) {
            tail = add_dependency(s, tail,
                                  (Dependency){.name = name,
                                               .at = token_of(it, R_NAME)->span,
                                               .options = options(s, required(it, R_VALUE))});
        }
    }
    return set;
}
static void dependencies(Manifest *m, const Node *value, Standing standing) {
    Syntax *s = &m->syntax;
    Dependency **tail = &m->dependencies;
    while (*tail) {
        tail = &(*tail)->next;
    }
    Names names = {0};
    for (const Node *f = listed(s, value, need_deps); f; f = f->next) {
        const char *name = new_name(s, &names, f, need_deps);
        if (!name) {
            continue;
        }
        const Span at = token_of(f, R_NAME)->span;
        const Node *v = required(f, R_VALUE);
        const Library library = library_labelled((Text){.data = name, .length = strlen(name)});
        const bool of_compiler = standing != WORKSPACE && is_name(s, v, "Compiler");
        if (of_compiler && library == LIBRARY_STD) {
            m->uses_std = true;
            m->std_span = at;
            continue;
        }
        if (of_compiler) {
            issue(s, span_of(v), "`Compiler` is where `std` is, and no other package");
            continue;
        }
        if (library != LIBRARY_NONE) {
            issue(s, at,
                  "every package has `core` with no entry, and `std` by `std: Compiler`, and no "
                  "other dependency is named so");
            continue;
        }
        const bool shared = standing != WORKSPACE && is_name(s, v, "Workspace");
        const char *path = shared ? NULL : source(s, v);
        if (shared || path) {
            tail = add_dependency(s, tail,
                                  (Dependency){.name = name,
                                               .path = path,
                                               .at = at,
                                               .value_at = span_of(v),
                                               .shared = shared});
        }
    }
}
static void apply_options(Manifest *m, Standing standing, const Dependency *set) {
    for (; set; set = set->next) {
        Dependency *to = find_dependency(m, set->name);
        // Each member of a workspace asks for `std` by itself.
        if ((m->uses_std || standing == WORKSPACE) &&
            library_labelled((Text){.data = set->name, .length = strlen(set->name)}) ==
                LIBRARY_STD) {
            m->std_options = set->options;
        } else if (to) {
            to->options = set->options;
        } else {
            issue(&m->syntax, set->at, "no dependency has this name");
        }
    }
}
// Takes what a package leaves to the workspace from there.
static void take_shared(Manifest *m, Standing standing, const Manifest *workspace) {
    Syntax *s = &m->syntax;
    for (Dependency **at = &m->dependencies; *at;) {
        Dependency *d = *at;
        const Dependency *shared = workspace ? find_dependency(workspace, d->name) : NULL;
        if (!d->shared) {
            if (shared) {
                issue(s, d->value_at,
                      "the workspace has a package of this name, which is taken by `Workspace`");
            }
        } else if (shared) {
            d->path = shared->path;
            d->options = shared->options;
        } else if (standing == PACKAGE) {
            issue(s, d->value_at,
                  "no workspace lists this package, so it has no dependency to take from one");
        } else if (workspace) {
            issue(s, d->at, "the workspace has no package of this name");
        }
        // What the workspace shares is not known where its file has errors.
        if (d->path) {
            at = &d->next;
        } else {
            *at = d->next;
        }
    }
}
static void members(Manifest *m, const Node *value) {
    Syntax *s = &m->syntax;
    Entry **tail = &m->members;
    Dependency **dependency = &m->dependencies;
    Names names = {0};
    for (const Node *it = listed(s, value, need_members); it; it = it->next) {
        const char *name = new_name(s, &names, it, need_members);
        if (!name) {
            continue;
        }
        const Node *of = required(it, R_VALUE);
        const char *path = string_value(s, of);
        if (!path) {
            continue;
        }
        if (strcmp(path, ".") != 0 && !inward(path)) {
            wrong(
                s, of,
                "a member is a folder in the workspace's own, as `\"library/std\"`, by a name that "
                "every system takes, or `\".\"` for that one");
            continue;
        }
        tail = push(s, tail, path, of);
        dependency = add_dependency(
            s, dependency,
            (Dependency){.name = name, .at = token_of(it, R_NAME)->span, .path = path});
    }
}
static void no_name_of_a_member(Manifest *m) {
    for (const Dependency *d = m->dependencies; d; d = d->next) {
        // The members come first.
        if (find_dependency(m, d->name) != d) {
            issue(&m->syntax, d->at, "a member of the workspace has this name");
        }
    }
}
// Reports each folder that has a name already, so a package has one in all members.
static void each_folder_once(Manifest *m) {
    Syntax *s = &m->syntax;
    Entry *inwards = NULL, *others = NULL;
    Entry **inward_tail = &inwards, **other_tail = &others;
    for (const Dependency *d = m->dependencies; d; d = d->next) {
        const char *folder = within(s->arena, d->path);
        const bool is_inward = folder && (!*folder || inward(folder));
        if (is_inward ? conflicts(inwards, folder) : entry_find(others, d->path) != NULL) {
            issue(
                s, d->at,
                "this folder has a name here already, or differs from one that has by its capitals "
                "alone");
        } else if (is_inward) {
            inward_tail = push(s, inward_tail, folder, NULL);
        } else {
            other_tail = push(s, other_tail, d->path, NULL);
        }
    }
}

bool unsafe_refused(const Manifest *manifest) {
    // An invalid manifest has no name or policy. Its own error refuses the build.
    return manifest->name && !manifest->unsafe_code;
}

// Finds the value of each field that `args` has.
static void find_parts(Syntax *s, const Node *args, Standing standing,
                       const Node *values[PART_COUNT]) {
    const bool ws = standing == WORKSPACE;
    for (const Node *it = args; it; it = it->next) {
        if (!field_name(s, it, need_field)) {
            continue;
        }
        const Token *name = token_of(it, R_NAME);
        Part part = PART_NAME;
        while (part < PART_COUNT && !equals(spelling(s, name), parts[part])) {
            ++part;
        }
        if (part == PART_COUNT || (ws ? part < PART_DEPENDENCIES : part == PART_MEMBERS)) {
            issue(s, name->span, "there is no field of this name");
        } else if (values[part]) {
            issue(s, name->span, "this field is set twice");
        } else {
            values[part] = required(it, R_VALUE);
            if (standing == MEMBER && part >= PART_SET_OPTIONS) {
                issue(s, name->span,
                      "a workspace lists this package, and has this field for all it lists, in "
                      "`workspace.hon`");
            }
        }
    }
}
// Reads the value of a field that no other hangs on.
static void read_part(Manifest *m, Part part, const Node *v, Standing standing) {
    Syntax *s = &m->syntax;
    switch (part) {
    case PART_NAME:
        m->name = string_value(s, v);
        m->name_span = span_of(v);
        if (m->name && !package_name(m->name)) {
            wrong(s, v, wrong_name);
        }
        break;
    case PART_VERSION: {
        const char *text = string_value(s, v);
        if (text && !version(text)) {
            wrong(s, v, "expected a version of three numbers, as `\"1.4.0\"`");
        }
        break;
    }
    case PART_EXECUTABLE:
        m->executable = string_value(s, v);
        m->executable_span = span_of(v);
        if (m->executable && !part_of_name(m->executable, strlen(m->executable))) {
            wrong(s, v,
                  "an executable is named as `\"game\"`: a lowercase letter, then lowercase "
                  "letters, digits and `_`, 32 at most, and no device of Windows, as `aux`");
        }
        break;
    case PART_UNSAFE:
    case PART_WINDOWED:
        if (v->kind != N_TRUE && v->kind != N_FALSE) {
            wrong(s, v, "expected `true` or `false`");
        } else if (part == PART_UNSAFE) {
            m->unsafe_code = v->kind == N_TRUE;
            m->unsafe_span = span_of(v);
        } else {
            m->windowed = v->kind == N_TRUE;
        }
        break;
    case PART_MACOS:
        m->macos = macos_version(s, v);
        if (!m->macos) {
            wrong(s, v, "expected a version of macOS from 13 on, as `26`: each program needs 12");
        }
        break;
    case PART_FILES:
        files(m, v);
        break;
    case PART_OPTIONS:
        m->options = options(s, v);
        break;
    case PART_PINS:
        if (standing != MEMBER) {
            wrong(s, v, unsupported);
        }
        break;
    case PART_ALLOW:
        m->allowed = packages(s, v);
        m->allow_span = span_of(v);
        break;
    case PART_EFFECTS:
        effect_lists(m, v);
        break;
    case PART_DEPENDENCIES:
    case PART_SET_OPTIONS:
    case PART_MEMBERS:
    case PART_COUNT:
        break;
    }
}
// Whether a field may say that it has nothing.
static bool optional(Part part) {
    return part == PART_VERSION || part == PART_EXECUTABLE || part == PART_MACOS ||
           part == PART_ALLOW || part == PART_EFFECTS;
}
static void read_parts(Manifest *m, const Node *value, Standing standing,
                       const Manifest *workspace) {
    Syntax *s = &m->syntax;
    const bool ws = standing == WORKSPACE;
    const Node *args = NULL;
    if (!called(s, value, ws ? "Workspace" : "Package", &args)) {
        wrong(s, value, ws ? need_workspace : need_package);
        return;
    }
    const Node *values[PART_COUNT] = {0};
    find_parts(s, args, standing, values);
    if (!values[ws ? PART_MEMBERS : PART_NAME]) {
        wrong(s, required(value, R_CALLEE), ws ? need_workspace : need_package);
    }
    if (values[PART_MEMBERS]) {
        members(m, values[PART_MEMBERS]);
    }
    if (values[PART_DEPENDENCIES]) {
        dependencies(m, values[PART_DEPENDENCIES], standing);
    }
    for (Part part = PART_NAME; part < PART_COUNT; ++part) {
        if (values[part] && !(optional(part) && is_name(s, values[part], "None"))) {
            read_part(m, part, values[part], standing);
        }
    }
    const Dependency *set =
        values[PART_SET_OPTIONS] ? set_options(s, values[PART_SET_OPTIONS]) : NULL;
    // What hangs on several fields is looked at where each is right.
    if (s->problems.error_count) {
        return;
    }
    if (m->has_files && !m->unsafe_code) {
        issue(s, m->file_span,
              "nothing checks what a file does in a program, so a package with one says "
              "`has_unsafe: true`");
    }
    if (m->name && library_named(m->name) != LIBRARY_NONE && (m->uses_std || m->dependencies)) {
        issue(s, m->uses_std ? m->std_span : m->dependencies->at,
              "every package depends on this one, so it depends on none");
    }
    if (ws) {
        no_name_of_a_member(m);
        each_folder_once(m);
    } else {
        take_shared(m, standing, workspace);
    }
    if (!s->problems.error_count) {
        apply_options(m, standing, set);
    }
}

void read_manifest(Manifest *m, Standing standing, const Manifest *workspace) {
    Syntax *s = &m->syntax;
    const Node *root = parse(s, HON);
    // As of an item of a module, with an error of syntax only that is told.
    const bool parsed = !s->problems.error_count;
    if (parsed) {
        read_parts(m, required(root, R_VALUE), standing, workspace);
    }
    if (s->problems.error_count) {
        *m = (Manifest){.syntax = *s, .state = parsed ? MANIFEST_WRONG : MANIFEST_UNPARSED};
    } else {
        m->state = MANIFEST_READ;
    }
}
