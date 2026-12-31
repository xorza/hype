#include "context.h"
#include "checker.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"

Checker item_context(Checked *checked, Module *module, Generics generics, Reading reading) {
    return (Checker){.checked = checked,
                     .arena = checked->program->arena,
                     .module = module,
                     .syntax = module->syntax,
                     .generics = generics,
                     .exposure = reading.exposure,
                     .reading_header = reading.is_header,
                     .indirect = reading.indirect};
}
