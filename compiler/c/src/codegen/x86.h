#pragma once
#include "codegen/image.h"
#include "sema/program/checked.h"

bool x86_code(Emitter *e, const Checked *checked, const bool *reachable);
