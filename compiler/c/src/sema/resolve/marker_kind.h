#pragma once
#include "syntax/node.h"
#include "syntax/token.h"

// What a marker is, by its name.
typedef enum {
    MARK_DERIVE,
    MARK_LANG,
    MARK_PRELUDE,
    MARK_LAYOUT,
    MARK_DEPRECATED,
    MARK_CASES,
    MARK_MUST_CLOSE,
    MARK_MUST_READ,
    MARK_SEALED,
    MARK_NON_EXHAUSTIVE,
    MARK_UNSIZED,
    MARK_EXACT,
    MARK_INTRINSIC,
    MARK_INSTRUCTION,
    MARK_PRECISE,
    MARK_UNIFORM,
    MARK_INLINE,
    MARK_COLD,
    MARK_PANICS_AT_CALLER,
    MARK_DEFAULT,
    // One of the program's own, a value of a struct: its name begins with a capital.
    MARK_OWN,
    // One in lower case that is none of those.
    MARK_UNKNOWN,
    MARK_COUNT
} MarkerKind;

MarkerKind marker_kind(const Syntax *s, const Node *attr);
// What names the marker: the last name of its path.
const Token *marker_name(const Node *attr);
// Whether the marker `attr`, a `@uniform`, says one to three things, each once.
bool says_uniform(const Syntax *s, const Node *attr);
// Whether a marker of the kind says something of `n`, which `parent` holds.
bool takes_marker(MarkerKind kind, const Node *n, const Node *parent);
// Tells of the marker `attr`, which says nothing where it stands.
void misplaced_marker(Syntax *s, const Node *attr);
void misplaced_marker_at(Syntax *s, MarkerKind kind, Span at);
// Tells of each marker of `n` that says nothing of it, and of each that is there already.
void place_markers(Syntax *s, const Node *n, const Node *parent);
