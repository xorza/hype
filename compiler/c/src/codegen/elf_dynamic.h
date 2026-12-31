#pragma once
#include "codegen/elf.h"
#include "codegen/image.h"
#include "source/text.h"
#include "target/platform.h"

Dynamic elf_tables(Buffer *image, Target target, const Imports *api, ElfSections *sections);
void elf_imports(Buffer *image, Dynamic *d, const Imports *api, ElfSections *sections);
