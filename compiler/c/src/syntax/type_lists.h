#pragma once
#include "syntax/parser.h"

// Whether the `<` that is next, after a name, opens a list of types.
bool at_type_list(Parser *p);
