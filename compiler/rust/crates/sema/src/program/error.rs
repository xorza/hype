use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use collections::{Id, index};
use manifest::ManifestError;
use source::{Diagnostic, FileId, Location, Note, Place, Severity, Span};
use syntax::{Mutability, Node, NodeId, NodeList, NumberType, Safety};

use crate::machine::Machine;
use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::condition::ConditionId;
use crate::program::def::{DefId, DefKind};
use crate::program::entry::Entry;
use crate::program::generic_param::GenericKind;
use crate::program::instance::InstanceId;
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::LangItem;
use crate::program::module::{Module, ModuleId};
use crate::program::package::{PackageId, Symbol};
use crate::program::reflected::FieldsIn;
use crate::program::result_source::ResultSource;
use crate::program::solve::UnmetWhy;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{TyId, TyKind};
use crate::program::types::NODES_MAX;
use crate::value::undefined::Undefined;

/// One thing wrong with the program that its syntax trees do not already say. `at` is the
/// place a reader is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SemaError {
    Manifest {
        file: FileId,
        error: ManifestError,
    },
    /// A package that declares the name of `first`, one added before it from another folder.
    PackageTwice {
        package: PackageId,
        first: PackageId,
    },
    /// A package that may have `unsafe` code, by its own word, where `file`, what is built or its
    /// workspace, does not list it: in `list`, where it has one.
    UnsafeNotAllowed {
        package: PackageId,
        file: FileId,
        list: Option<Span>,
        /// Where a manifest names it as a dependency.
        taken: Location,
    },
    /// A part of the language the compiler does not check yet.
    Unsupported {
        at: Location,
    },
    /// A `let` or a `mut` outside a function.
    GlobalBinding {
        at: Location,
    },
    /// A declaration of a name the language declares. `at` is the name.
    ReservedName {
        at: Location,
    },
    /// A pattern that binds, at `at`, the name of a value known as the program is compiled, which
    /// is declared at `declared`.
    ConstantInPattern {
        at: Location,
        declared: Location,
    },
    /// A second declaration of a name among those declared together: the items and the
    /// `use`s of a module, the fields of a struct, the parameters of a function. `at` is the
    /// name.
    Redeclared {
        at: Location,
        first: Location,
    },
    /// A file or a folder of a module's path that is not named as a name is written:
    /// `part`, which is no name, a keyword or `_`. It is about the module's file itself.
    ModuleName {
        module: ModuleId,
        part: Symbol,
    },
    /// A file at the module that the options of its package are.
    OptionsModule {
        module: ModuleId,
    },
    /// A module at `core`, or below a folder of that name, which starts a path in the package.
    CoreModule {
        module: ModuleId,
    },
    /// An option set that `package` does not declare. `at` is its name.
    OptionUnknown {
        at: Location,
        package: PackageId,
    },
    /// An option set a second time, by another entry of the same package. `at` is its name.
    OptionTwice {
        at: Location,
        first: Location,
    },
    /// An option set by a package that is not what is built. `at` is its name.
    OptionOfDependency {
        at: Location,
    },
    /// `@lang(name)` with a name no lang item has. `at` is the name.
    LangUnknown {
        at: Location,
    },
    /// `@lang(name)` on an item of another kind than the lang item `item`. `at` is the name.
    LangKind {
        item: LangItem,
        at: Location,
    },
    /// `@lang(name)` on an item that is not named as the lang item `item`. `at` is the item's
    /// name.
    LangName {
        item: LangItem,
        at: Location,
    },
    /// The lang item `item` declared a second time, at `at`, after `first`.
    LangTwice {
        item: LangItem,
        at: Location,
        first: Location,
    },
    /// The lang item `item`, declared at `at`, of another shape than the compiler's.
    LangShape {
        item: LangItem,
        at: Location,
    },
    /// The lang item `item`, which what is written at `at` takes as `by` says, and no
    /// package of the program declares.
    LangMissing {
        item: LangItem,
        by: LangUse,
        at: Location,
    },
    /// `@lang` with something else than one name, or a second on one item, or bare on an item
    /// that is no `impl` block. `at` is the marker.
    LangForm {
        at: Location,
    },
    /// An `@lang` block for a struct or an enum, whose functions its own block holds. `at` is
    /// the type.
    LangImplOfType {
        at: Location,
    },
    /// A method two traits give a type, `first` and `second`, neither its own. `at` is its
    /// name.
    MethodAmbiguous {
        at: Location,
        first: Location,
        second: Location,
    },
    /// A call that a method of the type itself, declared at `own`, fits as a trait's does, the
    /// trait `given_by`'s.
    MethodOwnAndTrait {
        at: Location,
        of: FieldsOwner,
        own: Location,
        given_by: DefId,
    },
    /// An associated type of an impl of a trait that states no type. `at` is its name.
    AssocTypeUnset {
        at: Location,
    },
    /// An associated type of an impl, at `at`, with a bound or a marker, which are the trait's to
    /// state.
    AssocBoundInImpl {
        at: Location,
    },
    /// An associated type of a trait, at `at`, that states a type, which each impl does.
    AssocTypeSet {
        at: Location,
    },
    /// An associated type, at `at`, that an impl gives `ty`, of no size of its own, where the trait
    /// declares it, at `declared`, with no `@unsized`.
    AssocUnsized {
        ty: TyId,
        at: Location,
        declared: Location,
    },
    /// An impl of `IntoIterator`, whose trait is at `at`, that fits a type with the impl of
    /// `Iterator` at `iterator_at`.
    IteratorConverted {
        at: Location,
        iterator_at: Location,
    },
    /// An impl for a must-close type, `ty`, of a trait not marked `@must_close`, whose default
    /// bodies may drop it. `at` is the trait written.
    ImplMustClose {
        ty: TyId,
        at: Location,
        trait_at: Location,
    },
    /// An impl for a type of no size of its own, `ty`, of a trait not marked `@unsized`, whose
    /// default bodies may hold one. `at` is the trait written.
    ImplUnsized {
        ty: TyId,
        at: Location,
        trait_at: Location,
    },
    /// What stands after the `:` of a substitution, at `at`, and is no format.
    FormatForm {
        at: Location,
    },
    /// A format with a part a value of `ty` does not have. `at` is the format.
    FormatOf {
        part: FormatPart,
        ty: TyId,
        at: Location,
    },
    /// A field of a type that names `Fmt`, written at `at`.
    FmtField {
        at: Location,
    },
    /// An associated type an impl states as a must-close type, `ty`, which a body generic
    /// over the trait may drop. `at` is its name.
    AssocMustClose {
        ty: TyId,
        at: Location,
    },
    /// A trait its own bounds lead back to. `at` is its name.
    TraitCycle {
        at: Location,
    },
    /// An impl of a trait written in neither the trait's module nor that of a struct or an
    /// enum its header names before any bare parameter. `at` is the trait written.
    ImplOrphan {
        at: Location,
        trait_at: Location,
    },
    /// A parameter of an impl of a trait that its header does not name, so no use of the
    /// trait tells its argument. `at` is the parameter.
    ImplParamUnused {
        at: Location,
    },
    /// An impl of a trait whose header some type fits as well as an earlier one's, `first`.
    /// `at` is the trait written.
    ImplOverlap {
        at: Location,
        first: Location,
    },
    /// An impl of the trait of an operator that fits a number or a `bool`, which has it from
    /// the compiler. `at` is the trait written.
    ImplOfBuiltin {
        at: Location,
    },
    /// An impl of a trait, or a block of functions, for a tuple with fields. `at` is the tuple.
    ImplOfTuple {
        at: Location,
    },
    /// An item of an impl of a trait that the trait does not declare. `at` is its name.
    ImplItemNotInTrait {
        at: Location,
        trait_def: DefId,
    },
    /// An item a trait declares with no default, `declared`, missing from an impl of it,
    /// `at`.
    ImplItemMissing {
        at: Location,
        declared: DefId,
    },
    /// A function of an impl of a trait whose parameters, own parameters, bounds or result
    /// are not the trait's, with the impl's arguments put in. `at` is its name.
    ImplSignature {
        at: Location,
        declared: DefId,
    },
    /// An impl of `Copy` for a type that is no struct and no enum, `ty`, whose copying the
    /// language decides. `at` is the trait written.
    CopyOfBuiltin {
        ty: TyId,
        at: Location,
    },
    /// An impl of `Copy` for a must-close type, `ty`. `at` is the trait written.
    CopyOfMustClose {
        ty: TyId,
        at: Location,
    },
    /// An impl of `Copy` for a type with a field, `field_at`, of a type that is not copied,
    /// `ty`. `at` is the trait written.
    CopyField {
        ty: TyId,
        at: Location,
        field_at: Location,
    },
    /// A name after a type, `T.Item`, that the traits of two of the type's bounds each declare as
    /// an associated type. `at` is the name.
    AssocOfTwo {
        ty: TyId,
        first: TraitRef,
        second: TraitRef,
        at: Location,
    },
    /// A name after a type, `T.Output`, that no trait of the type's bounds declares as an
    /// associated type. `at` is the name.
    NoAssocType {
        ty: TyId,
        at: Location,
    },
    /// A trait a type does not have, `goal`, at `at`: what a bound written at `bound_at` asks
    /// for, where one does, through the steps at `unmet_chains[chain_start..chain_end]`, the
    /// outermost first.
    Unmet {
        goal: TraitRef,
        at: Location,
        bound_at: Option<Location>,
        chain_start: u32,
        chain_end: u32,
        why: UnmetWhy,
    },
    /// An `unsafe impl` of no `unsafe trait`. `at` is its trait, or the block of one of none.
    ImplUnsafe {
        at: Location,
    },
    /// An impl of an `unsafe trait`, `trait_def`, that is no `unsafe impl`. `at` is its trait.
    ImplSafe {
        trait_def: DefId,
        at: Location,
    },
    /// An `unsafe impl` of `Send` or `Sync` for a type, `ty`, that is no struct and no enum.
    ThreadImplOfBuiltin {
        ty: TyId,
        at: Location,
    },
    /// A trait after a `+` at the end of a `fn` or a `dyn` type that is neither `Send` nor `Sync`.
    NoThreadMark {
        at: Location,
    },
    /// A dependency named as the first part of the path of a module of its package, `module`,
    /// so a `use` path that starts with the name could lead to either. `at` is the name in the
    /// manifest.
    DependencyNamesModule {
        at: Location,
        module: ModuleId,
    },
    /// An item with the name of a module beside it. `at` is the item's name.
    SharesModuleName {
        at: Location,
        module: ModuleId,
    },
    /// A `use` whose path leads to no module and no item of one.
    UnresolvedPath {
        at: Location,
    },
    /// A name nothing declares. `at` is the name.
    Unresolved {
        at: Location,
    },
    /// A name used where it is not seen: `seen` tells who sees it. `at` is the name.
    Unseen {
        at: Location,
        declared: Location,
        seen: Audience,
    },
    /// A name used where the condition of what it names, `needed`, is not known to hold. `at` is
    /// the name.
    NotKnownThere {
        at: Location,
        declared: Location,
        needed: ConditionId,
    },
    /// A condition of an impl of a trait, or of an item of a trait or of such an impl.
    WhenOfPart {
        at: Location,
    },
    /// What the language names in every build, under a condition. `at` is its name.
    WhenOfLanguage {
        at: Location,
    },
    /// The default of an effect that is not there in each build the effect is. `at` is its marker.
    WhenOfDefault {
        at: Location,
    },
    /// The field `name`, used where it is not seen at something else than its name.
    UnseenField {
        name: Symbol,
        at: Location,
        declared: Location,
        seen: Audience,
    },
    /// A type, trait or effect that `seen` sees, named in what `audience`, which is more, sees.
    /// `at` is the name.
    SeenByFewer {
        at: Location,
        declared: Location,
        seen: Audience,
        audience: Audience,
    },
    /// `pub(parent)` in a module with none above it. `at` is the `pub`.
    ParentAtTop {
        at: Location,
    },
    /// `Self` outside every `impl` block.
    SelfOutsideImpl {
        at: Location,
    },
    /// A parameter named `self` in an `impl` block that is no receiver: not the first, where
    /// `at` is its name, or of another type than the block's or a reference to it, where
    /// `at` is its type.
    Receiver {
        at: Location,
    },
    /// `at` is the method's name.
    NoMethod {
        of: FieldsOwner,
        at: Location,
    },
    /// A function of a type that takes no `self`, called on a value. `at` is its name.
    NoReceiver {
        at: Location,
        declared: Location,
    },
    /// An `impl` block with no trait for a struct of another module. `at` is the type
    /// written, and `declared` the struct.
    ImplElsewhere {
        at: Location,
        declared: Location,
    },
    /// An `impl` block with no trait for a type of the language: a number, `bool`, `()`,
    /// `Never` or a reference. `at` is the type written.
    ImplBuiltin {
        ty: TyId,
        at: Location,
    },
    /// An external function in an `impl` block. `at` is its name.
    ExternInImpl {
        at: Location,
    },
    /// A name, or what is written in its place, that is of another kind.
    Expected {
        what: Expected,
        at: Location,
    },
    Mismatch {
        expected: TyId,
        found: TyId,
        at: Location,
    },
    /// An impl of `Copy` for `ty`, a struct or an enum with a destructor. `at` is the header.
    CopyOfDestroyed {
        ty: TyId,
        at: Location,
    },
    /// An impl of `Destroy` for `ty`, no struct or enum. `at` is the header.
    DestroyOfBuiltin {
        ty: TyId,
        at: Location,
    },
    /// An impl of `Destroy` for `ty`, a must-close type. `at` is the header.
    DestroyOfMustClose {
        ty: TyId,
        at: Location,
    },
    /// A part moved out of a value of `ty`, which has a destructor, or ended by itself. `at`
    /// is the place.
    MoveOutOfDestroyed {
        ty: TyId,
        at: Location,
    },
    /// A call of a destructor by its name. `at` is the call.
    DestroyCalled {
        at: Location,
    },
    /// `@layout` naming another layout than `c`, or none.
    LayoutMarker {
        at: Location,
    },
    /// `@layout(c)` on an enum.
    LayoutOfEnum {
        at: Location,
    },
    /// A field of a `@layout(c)` struct whose type C lays out otherwise, or not at all. `at`
    /// is its type.
    LayoutField {
        at: Location,
    },
    /// `...` on a function of the program's own. `at` is the `...`.
    VariadicOwn {
        at: Location,
    },
    /// Fewer arguments than a variadic function's parameters.
    ArgumentCountLeast {
        least: u32,
        found: u32,
        at: Location,
    },
    /// An argument past `...` of a type a variadic function does not take.
    VariadicType {
        ty: TyId,
        at: Location,
    },
    /// A number literal with no suffix, in a place that states no type.
    LiteralWithoutType {
        at: Location,
    },
    LiteralOutOfRange {
        ty: NumberType,
        at: Location,
    },
    /// An operand of a type its operator does not take.
    Operand {
        ty: TyId,
        at: Location,
    },
    /// An assignment to what is not declared `mut`. `at` is what is assigned to.
    NotMutable {
        name: Symbol,
        at: Location,
        declared: Location,
    },
    /// The `comptime` binding named at `at`, or a part of it, assigned to or lent as `&mut`.
    ComptimeChanged {
        at: Location,
    },
    /// An assignment to what is no binding and no field of one.
    NotAPlace {
        at: Location,
    },
    /// What is reached through a `&` or a `*T`, assigned to or lent as `&mut`.
    BehindShared {
        through: Through,
        at: Location,
    },
    /// A place given away by its bare name, of a type that is not copied.
    NotCopyable {
        ty: TyId,
        at: Location,
    },
    /// What is reached through a reference or a pointer, given away or taken, of a type
    /// that is not copied.
    MoveOutOfReference {
        through: Through,
        at: Location,
    },
    /// What is reached through a reference, ended by `.move()` or `.drop()`, whatever its type.
    EndBehindReference {
        through: Through,
        at: Location,
    },
    /// A value of an array or a slice, of a type that is not copied, moved out of it.
    MoveOutOfIndex {
        at: Location,
    },
    /// A name of an arm, `name`, whose value the arm's guard takes.
    GuardTakes {
        name: Symbol,
        at: Location,
    },
    /// A name of an arm, `name`, that the arm's guard changes, or changes something through.
    GuardChanges {
        name: Symbol,
        at: Location,
    },
    /// A value of an array or a slice ended by `.move()` or `.drop()`, whatever its type.
    EndOfIndex {
        at: Location,
    },
    /// A slice given as a value, which a reference alone reaches.
    SliceValue {
        at: Location,
    },
    /// A `dyn`, of the type `ty`, given as a value, which a reference alone reaches.
    DynValue {
        ty: TyId,
        at: Location,
    },
    /// What a closure captures, moved out of it where its function does not own it, as
    /// `why` says.
    MoveOutOfCapture {
        name: Symbol,
        why: CaptureWhy,
        at: Location,
    },
    /// A binding a closure captures, `name`, changed by a closure taken as `&fn`, which
    /// changes nothing it holds.
    ClosureChanges {
        name: Symbol,
        at: Location,
    },
    /// A closure of `found` parameters where its `fn` takes `expected`.
    ClosureParams {
        expected: u32,
        found: u32,
        at: Location,
    },
    /// `?` or `fail` in a closure whose result nothing states yet.
    ClosureResult {
        at: Location,
    },
    /// A must-close value, of the type `ty`, that a closure takes for its own at `at`, which it
    /// would leave open where it is never called.
    CaptureMustClose {
        ty: TyId,
        at: Location,
    },
    /// A `dyn` of the trait `dyn_def`, whose function `function`, or one of a trait it
    /// builds on, a table cannot hold, as `why` says.
    NotDynCompatible {
        dyn_def: DefId,
        function: DefId,
        why: DynWhy,
        at: Location,
    },
    /// An index of other than one position or one range.
    IndexArgs {
        at: Location,
    },
    /// An index of a value of the type `ty`, which is no array or slice.
    NotIndexable {
        ty: TyId,
        at: Location,
    },
    /// `[]` where no type states what its values are.
    EmptyArray {
        at: Location,
    },
    /// `.move()` of a value in no place: `at` is the value.
    MoveOfValue {
        at: Location,
    },
    /// A place read, lent, moved or assigned a part of where it may hold no value: `moved` is
    /// what was moved out of it, where that is written. The two are one place where a turn of
    /// a loop moves what an earlier turn moved.
    UseAfterMove {
        at: Location,
        moved: Location,
    },
    /// `at` is the field's name.
    NoField {
        of: FieldsOwner,
        name: Symbol,
        at: Location,
    },
    /// A struct, tuple or variant value or pattern that leaves a field out. `at` is the
    /// value or the pattern.
    MissingField {
        name: Symbol,
        at: Location,
    },
    /// `mut` on a name a pattern binds as a reference, of the type `ty`.
    MutOfReference {
        ty: TyId,
        at: Location,
    },
    /// `at` is where the field `name` is written again.
    SetTwice {
        name: Symbol,
        at: Location,
    },
    /// A value with no name in a struct, tuple or variant value, or a pattern with none in
    /// such a pattern.
    UnlabeledField {
        at: Location,
    },
    /// A `..` where a value or a type is written.
    RestOutsidePattern {
        at: Location,
    },
    /// A `..` before other fields of its pattern.
    RestNotLast {
        at: Location,
    },
    /// `form` written after a value of `ty`, which is no `Option` or `Result` it takes.
    NotFallible {
        form: FallibleForm,
        /// Whether it is the other of the two.
        is_other: bool,
        ty: TyId,
        at: Location,
    },
    /// The value a number type's `function` converts, of `ty`, which is no number.
    ConvertedNotNumber {
        function: NumberFunction,
        ty: TyId,
        at: Location,
    },
    /// What `char`'s function is given, of `ty`, which is no integer.
    CharNotOfInteger {
        ty: TyId,
        at: Location,
    },
    /// A `char` given to a function of a number type that is not `u32.from`.
    ConvertedChar {
        at: Location,
    },
    /// `wrapping_from` from or to `ty`, a float, which has no low bits to keep.
    WrappingFloat {
        ty: TyId,
        at: Location,
    },
    /// The value a `for` loop is given, of `ty`, which it goes through no way.
    NotIterable {
        ty: TyId,
        at: Location,
    },
    /// `fail` in a function or a closure that returns no `Result`.
    FailOutsideResult {
        at: Location,
    },
    /// `?` on a value of the library's `item`, in a function or a closure that returns none.
    TryReturn {
        item: LangItem,
        at: Location,
    },
    /// `catch _` on a `Result` whose error type, `ty`, is must-close.
    ErrorDropped {
        ty: TyId,
        at: Location,
    },
    /// An `Err(…)` written as what a function or a closure returns.
    ErrReturned {
        at: Location,
    },
    /// The name of the one field of a variant, whose value and pattern have none for it.
    LabeledVariant {
        at: Location,
    },
    /// A named value among a call's arguments.
    LabeledArgument {
        at: Location,
    },
    ArgumentCount {
        expected: u32,
        found: u32,
        at: Location,
    },
    UnusedResult {
        at: Location,
    },
    /// A `break` or a `continue` in a `comptime for`, and in no loop inside it.
    LeaveUnrolled {
        at: Location,
    },
    /// A `comptime for` over something else than the fields or the variants of a type.
    ComptimeFor {
        at: Location,
    },
    /// A `comptime for` whose turns are more, with those of the body's loops before it, than
    /// a body is unrolled to.
    TooManyTurns {
        max: u32,
        at: Location,
    },
    /// The fields of `ty`, a struct whose members say by its arguments which it has, asked at
    /// `at` where one is not known.
    FieldsUnknown {
        ty: TyId,
        at: Location,
    },
    /// The fields of `ty`, which a member's condition needs to say which they are. `at` is the
    /// struct's name.
    ShapeCycle {
        ty: TyId,
        at: Location,
    },
    /// A struct with a `comptime if` or a `comptime for`, `at`, among its members, and no
    /// generic parameter for one to ask of.
    DerivedOfNothing {
        at: Location,
    },
    /// A field, named at `at`, by something else than a name or the `name` of a field or a
    /// variant.
    DerivedName {
        at: Location,
    },
    /// The pattern of a loop's variant with anything but one name in its parentheses.
    PayloadForm {
        at: Location,
    },
    /// A name for all that a variant holds, in a side of `|`.
    PayloadInOr {
        at: Location,
    },
    /// The name of all that a variant holds, where a value is written.
    PayloadAlone {
        at: Location,
    },
    /// A `comptime` block of fields among the arguments of a function.
    ComptimeFields {
        at: Location,
    },
    /// A field of the name another has, `first`, where a member gives it the name.
    DerivedTwice {
        name: Symbol,
        at: Location,
        first: Location,
    },
    /// A marker in lower case that the compiler does not know where it is written.
    MarkerUnknown {
        at: Location,
    },
    /// `@exact` on a parameter whose fields make it so.
    ExactAlready {
        at: Location,
    },
    /// `@exact` on anything but a type parameter of a struct or an enum.
    ExactPlace {
        at: Location,
    },
    /// `@inline` or `@cold` on anything but a function with a body.
    HintPlace {
        at: Location,
    },
    /// A marker on a test.
    TestMarker {
        at: Location,
    },
    /// A test in an item of its module.
    TestPlace {
        at: Location,
    },
    /// `@inline`, `@cold` or `@deprecated` written twice on one item.
    WrittenTwice {
        at: Location,
        first: Location,
    },
    /// `@deprecated` without one text that says what to use.
    DeprecatedForm {
        at: Location,
    },
    /// `@deprecated` on what has no name of its own.
    DeprecatedPlace {
        at: Location,
    },
    /// A marker that is no value of a struct. `at` is what it is.
    MarkerForm {
        at: Location,
    },
    /// Two markers of the type `ty` on one field, variant, type or function.
    MarkerTwice {
        ty: TyId,
        at: Location,
        first: Location,
    },
    /// The marker of the type `ty` asked of a field or a type that has none.
    NoMarker {
        ty: TyId,
        at: Location,
    },
    /// The fields of an enum, `ty`, asked at `at`.
    FieldsOfEnum {
        ty: TyId,
        at: Location,
    },
    /// The name at `at`, read of a `what`, which has nothing of the name.
    NoReflection {
        what: Reflecting,
        at: Location,
    },
    /// `x.get(f)`, at `at`, where `f` is a field of `of`, and `x` a `found`.
    GetOfOther {
        of: FieldsIn,
        found: FieldsIn,
        at: Location,
    },
    /// `x.field(name)` with a name known only as the program runs.
    FieldNameUnknown {
        at: Location,
    },
    /// A `break` or a `continue` outside every loop.
    OutsideLoop {
        at: Location,
    },
    /// An `unsafe` block or an `extern` function in a package that does not allow them.
    UnsafeRefused {
        at: Location,
    },
    /// A call of an `unsafe fn` outside an `unsafe` block.
    UnsafeCall {
        at: Location,
    },
    /// What a pointer points to, read or written outside an `unsafe` block. `at` is the `*`.
    UnsafeDeref {
        at: Location,
    },
    /// An `unsafe fn` given where a `fn` type is taken, which is called outside a block.
    UnsafeFnValue {
        at: Location,
    },
    /// A function of an impl of a trait written `fn` where the trait's is an `unsafe fn`, or
    /// the other way. `at` is its name.
    ImplSafety {
        declared: Safety,
        at: Location,
        declared_at: Location,
    },
    /// `@intrinsic` on a function the compiler does not supply. `at` is its name.
    UnknownIntrinsic {
        at: Location,
    },
    /// `@intrinsic` on a function the compiler supplies, of another shape than the one it
    /// takes. `at` is its name.
    IntrinsicShape {
        intrinsic: Intrinsic,
        at: Location,
    },
    /// A function marked `@intrinsic` with a body. `at` is the body.
    IntrinsicBody {
        at: Location,
    },
    /// An `extern` function declared without `unsafe`. `at` is its `extern`.
    SafeExtern {
        at: Location,
    },
    /// A function with no body that is not `extern`. `at` is its name.
    MissingBody {
        at: Location,
    },
    /// An `extern` function with a body. `at` is the body.
    ExternBody {
        at: Location,
    },
    /// A struct that holds itself by value. `at` is the field's type that closes the circle.
    Cycle {
        def: DefId,
        at: Location,
    },
    /// A struct with more bytes than a value has. `at` is its name.
    TooLarge {
        at: Location,
    },
    /// A value of a type no struct holds, of a function at `at`, that is too large to lay
    /// out: an array of more bytes than a value has.
    ValueTooLarge {
        ty: TyId,
        at: Location,
    },
    /// A type an `extern` function does not take or return. `at` is the type.
    ExternType {
        at: Location,
    },
    /// A use of a place that a loan of it still in use forbids: any while it is lent as
    /// `&mut`, and one that changes, moves or lends it as `&mut` while it is lent as `&`.
    /// `at` is what uses it.
    LentConflict {
        at: Location,
        access: Access,
        lent: Lent,
    },
    /// A place that ends while a reference to it may still be used.
    EndedWhileLent {
        lent: Lent,
        ended: Ended,
        outlived: Outlived,
        /// Its type, where it is a constant that would last if that were `Copy`.
        uncopied: Option<TyId>,
    },
    /// A reference from the parameter `stored` stored in what the parameter `owner` reaches,
    /// which no signature can show: the caller would have to keep `stored` as long as
    /// `owner`. `at` is what stores it.
    OutlivesOwner {
        at: Location,
        stored: Symbol,
        owner: Symbol,
        by: StoredBy,
    },
    /// An assignment to what a reference or a pointer refers to, of `ty`, a type of no size of
    /// its own.
    UnsizedAssigned {
        ty: TyId,
        at: Location,
    },
    /// A result, of the type at `ret`, that may borrow from each of `sources`, several of the
    /// parameters `params` written in `file`, with no `from` to say which.
    SeveralSources {
        file: FileId,
        params: NodeList,
        ret: NodeId,
        sources: Id<[ResultSource]>,
    },
    /// `from` after a result's type, or a parameter's name it leaves out of a `fn` type.
    From {
        why: FromWhy,
        at: Location,
    },
    /// A result that refers to what the parameter `from` refers to, which the function's
    /// result does not depend on by `rule`. `at` is what gives the result.
    ResultSource {
        at: Location,
        from: Symbol,
        rule: ResultRule,
        /// Whether `from` after the result's type may name it.
        can_name: bool,
    },
    /// `function`, whose result refers to what it is lent, given at `at` as a `fn` whose result
    /// is a type parameter's: it holds none of the call's arguments.
    FnGivesArgument {
        function: DefId,
        at: Location,
    },
    /// A `main` or a test that takes or returns something no run starts or ends with. `at` is
    /// its name.
    EntrySignature {
        entry: Entry,
        at: Location,
    },
    /// A `main` or a test whose error, of the type `ty`, has no text. `at` is its name.
    EntryErrorHidden {
        entry: Entry,
        ty: TyId,
        at: Location,
    },
    /// A `main` or a test whose error, of the type `ty`, is must-close. `at` is its name.
    EntryErrorKept {
        entry: Entry,
        ty: TyId,
        at: Location,
    },
    /// An effect of a `uses` list passed in no way its place takes, as `why` says.
    EffectForm {
        why: EffectFormWhy,
        at: Location,
    },
    /// An effect a `uses` list names twice. `at` is the second.
    EffectTwice {
        at: Location,
    },
    /// A function of an effect that every implementation cannot be called with, or one of an
    /// implementation that declares an effect.
    OperationForm {
        why: OperationWhy,
        at: Location,
    },
    /// What an `impl` block of an effect cannot have.
    EffectBlock {
        why: EffectBlockWhy,
        at: Location,
    },
    /// `@default` on something else than an impl of an effect for a struct with no fields.
    DefaultForm {
        at: Location,
    },
    /// A second impl of an effect marked `@default`.
    DefaultTwice {
        at: Location,
        first: Location,
    },
    /// `dyn` of an effect that is no type of a value, or its name written as a reference to one.
    EffectDyn {
        effect: DefId,
        why: EffectDynWhy,
        at: Location,
    },
    /// A call at `at` of `callee`, which uses `effect`, in code of `user` that does not.
    EffectUndeclared {
        effect: DefId,
        callee: EffectCallee,
        user: EffectUser,
        at: Location,
    },
    /// A `main` or a test uses an effect no impl of which is marked `@default`. `at` is its
    /// name.
    EntryEffect {
        entry: Entry,
        effect: DefId,
        at: Location,
    },
    /// A `main` or a test uses an effect as a `dyn`. `at` is its name.
    EntryDyn {
        entry: Entry,
        effect: DefId,
        at: Location,
    },
    /// An argument of an operation of `effect`, called at `at`, that may call the operation's
    /// own implementation as it runs.
    OperationReached {
        effect: DefId,
        held: EffectHeld,
        at: Location,
    },
    /// An implementation of `effect`, given to a `with` at `at`, that may call another
    /// effect's as an operation of it runs.
    ImplementationReaches {
        effect: DefId,
        held: EffectHeld,
        at: Location,
    },
    /// A manifest names its package's executable, and the package has no `fn main`. `at` is the name.
    ExecutableOfNothing {
        at: Location,
    },
    /// A `fn main` with generic parameters. `at` is its name.
    GenericMain {
        at: Location,
    },
    /// An instance of a generic function made `INSTANCE_DEPTH_MAX` deep inside others, at
    /// the call that makes it.
    InstanceTooDeep {
        instance: InstanceId,
    },
    /// An instance of a generic function whose arguments have more than [`NODES_MAX`] nodes, which
    /// the body of `caller` makes at `at`.
    InstanceTooLarge {
        def: DefId,
        caller: InstanceId,
        at: Location,
    },
    /// The call that makes one instance more than a program may have.
    TooManyInstances {
        at: Location,
        /// The most instances the program may have.
        max: usize,
    },
    /// Generic arguments written for what takes none.
    NotGeneric {
        at: Location,
    },
    /// Generic arguments of `def`, a struct's, an enum's or a function's, written more than
    /// it has parameters, or fewer than it has with no default: `found` of them.
    GenericArgCount {
        def: DefId,
        found: u32,
        at: Location,
    },
    /// The argument of a value parameter of the type `ty` written as something else than
    /// an integer literal of the type, a value parameter of it, or a comptime value of it.
    ValueArg {
        ty: TyId,
        at: Location,
    },
    /// A must-close type, `ty`, as the argument of a type parameter, `param` of `def`, with
    /// no `@must_close`, which may drop it.
    MustCloseArg {
        ty: TyId,
        of: ArgOf,
        at: Location,
    },
    /// An argument, `ty`, of a type parameter with no `@unsized` or of an array's values,
    /// whose values have no size the type states.
    UnsizedArg {
        ty: TyId,
        of: ArgOf,
        at: Location,
    },
    /// A value of no size its type, `ty`, states, held where the type is written at `at`.
    UnsizedValue {
        ty: TyId,
        at: Location,
    },
    /// `Array` with other than a type and a length, at `at`: `found` arguments.
    ArrayArgs {
        found: u32,
        at: Location,
    },
    /// A binding of a body, named at `at` where a value the program is compiled with is
    /// needed: in a comptime value, or in a type.
    NotComptime {
        at: Location,
    },
    /// A comptime value, `def`, that needs its own value to be computed, named at `at`.
    ComptimeCycle {
        def: DefId,
        at: Location,
    },
    /// A comptime value, named at `at`, under more than `max` others that wait on it.
    ComptimeTooDeep {
        max: usize,
        at: Location,
    },
    /// A comptime value, `def`, whose computing panicked at `panicked`.
    ComptimePanicked {
        def: DefId,
        /// What the panic says.
        what: Symbol,
        panicked: Location,
    },
    /// A comptime value, `def`, whose computing did what no checked program does, in the
    /// `unsafe` code at `inside`.
    ComptimeUndefined {
        def: DefId,
        what: Undefined,
        inside: Location,
    },
    /// A comptime value, `def`, whose computing calls `callee`, an external function, which
    /// the compiler does not run.
    ComptimeExtern {
        def: DefId,
        callee: DefId,
    },
    /// A comptime value, `def`, whose computing makes a system call.
    ComptimeSyscall {
        def: DefId,
    },
    /// A comptime value, `def`, that has a pointer or a `&mut` to a block of the heap.
    ComptimeHeld {
        def: DefId,
    },
    /// A comptime value, `def`, that refers to a block of the heap and to a `ty`, which is not `Copy`.
    ComptimeMoved {
        def: DefId,
        ty: TyId,
    },
    /// What the function of a `comptime` value has beside its heap and its result, or the function,
    /// where it takes no heap.
    ComptimeFnShape {
        at: Location,
    },
    /// A comptime value, `def`, whose computing takes more than `fuel` steps.
    ComptimeOutOfFuel {
        def: DefId,
        fuel: u64,
    },
    /// A comptime value, `def`, whose calls go deeper than the interpreter takes them, at
    /// the call `at`.
    ComptimeTooDeepCalls {
        def: DefId,
        at: Location,
    },
    /// A type parameter's default that needs itself to be read.
    DefaultCycle {
        at: Location,
    },
    /// A name for a type that the type needs, `def`, declared at `at`.
    TypeNameCycle {
        def: DefId,
        at: Location,
    },
    /// A `comptime` binding of a body that names a type written out.
    TypeNameInBody {
        at: Location,
    },
    /// A default given to a function's or an `impl` block's type parameter.
    DefaultRefused {
        at: Location,
    },
    /// A parameter without a default after one with one, `default`.
    DefaultNotLast {
        at: Location,
        default: Location,
    },
    /// A value parameter whose type is no integer type. `at` is the type.
    ValueParamType {
        at: Location,
    },
    /// A generic argument left out of an expression that nothing in its statement states:
    /// the parameter's `name`.
    CannotInfer {
        name: Symbol,
        at: Location,
    },
    /// A value read by what its type is, a method called on it or a field named, before
    /// anything in the body states that type.
    TypeNotKnown {
        at: Location,
    },
    /// An expression whose type has more than [`NODES_MAX`] nodes.
    TypeTooLarge {
        at: Location,
    },
    /// A field of a variant written `pub`: a variant's fields are seen where its enum is.
    PubInVariant {
        at: Location,
    },
    /// A variant or a struct written as its form is not: a variant with fields or a struct
    /// without `()`, or a variant with none with `()`. `at` is what is written.
    VariantForm {
        of: FieldsOwner,
        at: Location,
    },
    /// `at` is the variant's name.
    NoVariant {
        def: DefId,
        at: Location,
    },
    /// A part of a place that a pattern binds, of a type that is not copied: the place stays
    /// where it is, and is given to the pattern with `.move()`. `at` is the binding.
    MoveInPattern {
        ty: TyId,
        at: Location,
    },
    /// A `match` that leaves values out: `missing` is one, as a pattern is written.
    NonExhaustive {
        missing: Symbol,
        /// The enum it is of, where that is one whose variants may grow.
        grows: Option<Location>,
        at: Location,
    },
    /// An arm of `found` patterns, where `expected` values are matched.
    ArmPatterns {
        expected: u32,
        found: u32,
        at: Location,
    },
    /// `.Circle`, matched against a value of `ty`, which is no enum.
    VariantOfNoEnum {
        ty: TyId,
        at: Location,
    },
    /// `.Circle` where no pattern stands.
    VariantOutOfPattern {
        at: Location,
    },
    /// `@non_exhaustive` on what is no `export enum`.
    NonExhaustiveMarker {
        at: Location,
    },
    /// A pattern of `let` or `for` that may not match: `missing` is a value it
    /// does not.
    Refutable {
        missing: Symbol,
        /// The enum it is of, where that is one whose variants may grow.
        grows: Option<Location>,
        at: Location,
    },
    /// The pattern of an `is` that every value matches.
    AlwaysMatches {
        at: Location,
    },
    /// A name an `is` binds where nothing stands that could read it.
    BoundUnread {
        at: Location,
    },
    /// A name an arm of a `comptime match` binds.
    ComptimeArmBinds {
        at: Location,
    },
    /// An arm, or a side of `|`, that no value reaches: `covered` is where every value it
    /// matches is matched before it.
    Unreachable {
        at: Location,
        covered: Location,
    },
    /// A side of `|` that binds a name the first side does not, or does not bind one it does,
    /// or binds it as another `mut`. `at` is the side, or the binding.
    OrBinding {
        name: Symbol,
        differs: OrDiffers,
        at: Location,
    },
    /// A `match` or a `let` whose patterns are too many to check: `|` inside `|` multiplies
    /// the cases each arm has.
    PatternTooComplex {
        at: Location,
    },
    /// `.drop()` of a must-close value, which ends only by being taken apart.
    DropMustClose {
        ty: TyId,
        at: Location,
    },
    /// A must-close value that may end where it is not closed: `name` is the binding it is
    /// or is a part of, where it is one, and `at` where it ends.
    NotClosed {
        name: Option<Symbol>,
        at: Location,
    },
    /// A tuple pattern against a value of `ty`, which is no tuple.
    TuplePattern {
        ty: TyId,
        at: Location,
    },
    /// `defer` of what is no call.
    DeferForm {
        at: Location,
    },
    /// A `break`, a `continue` or a `return` in a deferred call, which would leave it at
    /// the block's exit.
    JumpFromDefer {
        at: Location,
    },
}

/// What takes a type argument held to whether it may be must-close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArgOf {
    /// The type parameter `name` of `def`.
    Param { def: DefId, name: Symbol },
    /// An array, the type of its values.
    Element,
}

/// What a field or a method is looked for in: a type, a struct or an enum named without
/// its arguments, or a variant of an enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldsOwner {
    Ty(TyId),
    Def(DefId),
    Variant { def: DefId, variant: u32 },
}

impl FieldsOwner {
    /// The owner as a message names it: `Shape.Circle` for a variant.
    fn phrase(self, program: &Program) -> String {
        match self {
            Self::Ty(ty) => program.ty_phrase(ty),
            Self::Def(def) => format!("`{}`", program.item_name(def)),
            Self::Variant { def, variant } => format!(
                "`{}.{}`",
                program.item_name(def),
                &program.symbols[program.variants(def)[index::to_usize(variant)].name]
            ),
        }
    }
}

/// How a side of `|` differs from the first in a name it binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrDiffers {
    /// The first side binds it, and this one does not.
    Missing,
    /// This side binds it, and the first does not.
    Extra,
    /// The two sides bind it as `mut` and not.
    Mutability,
}

/// What a body does to a place that a loan forbids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Assign,
    Lend,
    LendMut,
    Move,
    Destroy,
}

/// A loan an error is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lent {
    /// The place lent, as the body names it: none for a value in no place.
    pub(crate) place: Option<Location>,
    /// What lends it.
    pub(crate) at: Location,
    pub(crate) mutability: Mutability,
}

/// Where a place that a reference outlives ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// A binding's, where its block ends, or a parameter's, where the function does: `at` is
    /// the end.
    Scope { at: Location },
    /// A value in no place's, where its statement ends: `at` is the value.
    Statement { at: Location },
}

/// Whose body stores a reference where it may not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoredBy {
    Function,
    Closure,
}

/// What a reference to a place that ends is still used as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outlived {
    /// By what comes after the place's end in the body.
    Use,
    /// As the function's result, or what the result refers to.
    Result,
}

/// The rule of `DESIGN.md` that says what a function's result depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultRule {
    /// A function's: the one parameter that holds a reference.
    Params,
    /// A method's: `self`.
    SelfBorrow,
    /// A method's that takes `self` by value: what that refers to.
    SelfInner,
    /// What an impl gives for the associated type its trait's function gives, which a caller
    /// that knows the trait alone sees no reference in: what `self` and the trait's arguments
    /// refer to.
    Assoc,
    /// A part of a type parameter's type, in one instance or in an impl of the parameter's trait:
    /// the values given of the type.
    Param,
    /// Either of the two, of what is taken out of a value of a type parameter: nothing.
    Unseen,
    /// An operation's of an effect: the one other parameter that holds a reference.
    Operation,
    /// A closure's, where its `fn` type gives a type parameter: what it captures by reference.
    Given,
    /// What `from` after its type names.
    From,
    /// One of `from static`: nothing lent.
    Static,
    /// A closure's: what the `fn` type it is given as says.
    Closure,
    /// One with nothing to depend on: the program's constant data.
    Constant,
}

impl ResultRule {
    /// Whether `from` may name a parameter in place of what the rule says.
    pub(crate) const fn gives_way(self) -> bool {
        matches!(
            self,
            Self::Params | Self::SelfBorrow | Self::SelfInner | Self::Constant
        )
    }
}

/// Why `from` after a result's type does not say what the result borrows from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FromWhy {
    /// The function has no parameter of the name.
    NoParam(Symbol),
    /// The result holds no reference that its type writes.
    NoResult,
    /// The parameter, of the type, holds no reference.
    NoReference(TyId),
    /// It names the `self` of an operation, whose implementation the next operation may change.
    Implementation,
    /// It names an effect whose implementation the next operation may change.
    Effect(DefId),
    /// `inner` names an effect, which is no parameter.
    InnerEffect(DefId),
    /// `inner` names a parameter given by value, whose name alone says what it refers to.
    InnerByValue(Symbol),
    /// The rule of `DESIGN.md` says the same.
    Known,
    /// It does not name a parameter of a `fn` type that has a name.
    Unnamed,
    /// `static` stands beside a name, which lets the program's constant data back already.
    StaticBeside,
}

/// Why a table of a `dyn` cannot hold a function of its trait, as Rust's dyn compatibility
/// rules say
/// ([reference: dyn compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DynWhy {
    /// It has parameters of its own, a table a slot for each of their arguments.
    Generic,
    /// It takes no `self`, which a call through a `dyn` is given.
    NoSelf,
    /// It names `Self` past its `self`, which a `dyn` hides.
    SelfType,
    /// It uses an effect as no `dyn`, compiled for each implementation.
    Effect,
}

/// Why an effect is not written as a `uses` list of its kind has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectFormWhy {
    /// An external function's is a `dyn`, and it is passed none.
    Extern,
    /// A `fn` type's is no `dyn`.
    FnTy,
}

/// Why `dyn` of an effect is no type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectDynWhy {
    /// An operation of the effect changes its implementation.
    Changed,
    /// It stands behind no `&`.
    Behind,
    /// It has a mark, `+ Send`, which it is without one.
    Marked,
}

/// Why a function of an effect is no operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationWhy {
    /// It takes no `self`.
    NoSelf,
    /// It takes `self` by value, which would end the implementation.
    ByValue,
    /// It has generic parameters of its own.
    Generic,
    /// It names `Self` past its `self`.
    SelfType,
    /// It has a body.
    Body,
    /// It declares an effect.
    Uses,
}

/// What an `impl` block of an effect cannot have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectBlockWhy {
    /// Generic parameters of its own.
    Generic,
    /// A `Self`.
    SelfName,
}

/// What code that uses an effect it does not declare is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectUser {
    Function(DefId),
    /// A comptime value.
    Comptime,
}

/// What a call that uses an effect calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectCallee {
    Function(DefId),
    /// A `fn`, whose type names the effect.
    Fn,
    /// The effect's name where a value is: a reference to what is in force.
    Reference,
}

/// What an operation, or an implementation, holds of an effect's implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectHeld {
    /// A closure that uses it.
    Used,
    /// What the parameter or the captures of this name refer to, which may hold a closure
    /// that uses it.
    Unknown(Symbol),
    /// A value of a type parameter, which may be such a closure.
    Param,
}

/// What a place that is not the body's own is reached through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Through {
    Reference,
    Pointer,
}

impl Through {
    const fn phrase(self) -> &'static str {
        match self {
            Self::Reference => "a reference",
            Self::Pointer => "a pointer",
        }
    }
}

/// Why what a closure captures is not moved out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureWhy {
    /// It holds a reference to the binding, written without `move`.
    ByReference,
    /// It holds the value, but is taken as `&fn` or `&mut fn`, so it may be called again.
    CalledAgain,
}

/// How what is written takes a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangUse {
    /// An operator, as `+` and `?`, calls the trait's function.
    Operator,
    /// A string literal pattern is compared by the trait's function.
    Pattern,
    /// A name, as `Option` and `Some`, names it.
    Name,
    /// `T.checked_from(x)` gives an `Option`.
    Checked,
    /// `a..b` is a `Range`, and `a..=b` a `RangeInclusive`.
    Range,
    /// The value of a `Box` is changed by it.
    Box,
    /// A literal with substitutions is a `Fmt`.
    Literal,
    /// A number is shown by it.
    Show,
    /// A number is read by it.
    Parse,
    /// The error a `main` or a test returns is printed by it.
    EntryError(Entry),
    /// A run of tests asks it which one to run.
    Test,
}

/// A part of a substitution's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatPart {
    Width,
    Precision,
    Hex,
}

/// A function of a number type or of `char` that converts a number, as `DESIGN.md`'s Numbers section
/// names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberFunction {
    From,
    WrappingFrom,
    CheckedFrom,
}

impl NumberFunction {
    /// The function of a type of the kind `of` that `name` names, where it names one.
    pub(crate) fn of(of: TyKind, name: &str) -> Option<Self> {
        match (of, name) {
            (TyKind::Int(_) | TyKind::Float(_) | TyKind::Char, "from") => Some(Self::From),
            (TyKind::Int(_) | TyKind::Float(_) | TyKind::Char, "checked_from") => {
                Some(Self::CheckedFrom)
            }
            (TyKind::Int(_) | TyKind::Float(_), "wrapping_from") => Some(Self::WrappingFrom),
            _ => None,
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::From => "`from`",
            Self::WrappingFrom => "`wrapping_from`",
            Self::CheckedFrom => "`checked_from`",
        }
    }
}

/// A form of `DESIGN.md`'s Errors section that takes an `Option` or a `Result` apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FallibleForm {
    Try,
    Else,
    Catch,
}

impl FallibleForm {
    const fn text(self) -> &'static str {
        match self {
            Self::Try => "`?`",
            Self::Else => "`else`",
            Self::Catch => "`catch`",
        }
    }

    /// The one type it takes apart; `None` where it takes either.
    pub(crate) const fn takes(self) -> Option<LangItem> {
        match self {
            Self::Try => None,
            Self::Else => Some(LangItem::Option),
            Self::Catch => Some(LangItem::Result),
        }
    }
}

/// What a program reads something of as it is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reflecting {
    Type,
    Field,
    Variant,
    /// The fields or the variants of a type.
    List,
}

/// A kind of thing a place takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expected {
    Type,
    Value,
    Function,
    Trait,
    Effect,
    TraitOrEffect,
}

impl SemaError {
    /// The error as a reader sees it, in the program it was found in.
    pub(crate) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let text = |at: Location| {
            let (start, end) = (at.span.start(), at.span.end());
            &program.files()[at.file].text()[index::to_usize(start)..index::to_usize(end)]
        };
        let symbol = |name: Symbol| &program.symbols[name];
        let trait_word = |def| {
            if program.is_effect(def) {
                "effect"
            } else {
                "trait"
            }
        };
        let note = |message: &str, location: Location| {
            vec![Note {
                message: String::from(message),
                location: Some(location),
            }]
        };
        let lent_place = |lent: Lent| match lent.place {
            Some(place) => format!("`{}`", text(place)),
            None => String::from("this value"),
        };
        let lent_as = |lent: Lent| match lent.mutability {
            Mutability::Shared => "",
            Mutability::Mutable => " as `&mut`",
        };
        // A `comptime if`'s condition and a `comptime match` have no name of their own.
        let comptime = |def: DefId| {
            let file = program.def_file(def);
            let ast = &program.asts[file];
            match ast.node(program.defs[def].node) {
                Node::Comptime { inner } if matches!(ast.node(inner), Node::Match { .. }) => {
                    String::from("what this matches")
                }
                Node::Comptime { .. } | Node::If { .. } => String::from("this condition"),
                _ => format!("`{}`", program.item_name(def)),
            }
        };
        // The enum whose variants may grow, which is what a `match` leaves out.
        let grown = |grows: Option<Location>| {
            grows.map_or_else(Vec::new, |at| {
                note(
                    "this enum is `@non_exhaustive`: another package covers the variants it may gain \
                     by `_`",
                    at,
                )
            })
        };
        let named = |package| {
            let package = &program.packages[package];
            let manifest = package.manifest().expect("a package with a name");
            let at = Location {
                file: package.manifest_file,
                span: manifest.name_at(),
            };
            (manifest.name().text(), at)
        };
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::Manifest { file, error } => return error.diagnostic(file),
            Self::PackageTwice { package, first } => {
                let (name, at) = named(package);
                notes = note("the first is here", named(first).1);
                (
                    format!("another package of this build has the name `{name}`"),
                    at,
                )
            }
            Self::UnsafeNotAllowed {
                package,
                file,
                list,
                taken,
            } => {
                let (name, _) = named(package);
                return Diagnostic {
                    severity: Severity::Error,
                    message: format!(
                        "`{name}` may have `unsafe` code, which this file allows only to the \
                         packages it lists, as `allow_unsafe = [\"{name}\"]`"
                    ),
                    place: list.map_or(Place::File(file), |span| {
                        Place::Span(Location { file, span })
                    }),
                    notes: note("it is taken here", taken),
                };
            }
            Self::Unsupported { at } => (String::from("the compiler does not check this yet"), at),
            Self::GlobalBinding { at } => (
                String::from(
                    "a binding outside a function is `comptime`: a program has no global state",
                ),
                at,
            ),
            Self::ReservedName { at } => (
                format!(
                    "`{}` is the language's name, and a program cannot declare it",
                    text(at)
                ),
                at,
            ),
            Self::ConstantInPattern { at, declared } => {
                notes = note("declared here", declared);
                (
                    format!(
                        "`{0}` is a constant, and a name in a pattern is a new one: compare with \
                         it, as `n if n == {0}` does, or give what is bound another name",
                        text(at)
                    ),
                    at,
                )
            }
            Self::Redeclared { at, first } => {
                notes = note("declared here", first);
                (format!("`{}` is already declared", text(at)), at)
            }
            Self::OptionsModule { module } => {
                let message = String::from(
                    "the module `options` is the options that `package.hype` declares, so no file \
                     is it too",
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::CoreModule { module } => {
                let message = String::from(
                    "`core` starts a path in the package that every other one sees, so no module \
                     of a package's own is named so",
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::OptionUnknown { at, package } => (
                format!("`{}` has no option `{}`", named(package).0, text(at)),
                at,
            ),
            Self::OptionTwice { at, first } => {
                notes = note("the first is here", first);
                (format!("the option `{}` is set twice", text(at)), at)
            }
            Self::OptionOfDependency { at } => (
                String::from(
                    "the options of a dependency are set by the package that is built, or by its \
                     workspace: another one takes them as they are",
                ),
                at,
            ),
            Self::ModuleName { module, part } => {
                let message = format!(
                    "`{}` names no module: a file or a folder under `{}` is named as a name \
                     is written, and no keyword",
                    symbol(part),
                    Module::FOLDER
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::LangUnknown { at } => (format!("`{}` names no lang item", text(at)), at),
            Self::LangKind { item, at } => (
                format!(
                    "`@lang({})` marks {}",
                    item.marker(),
                    match item.kind() {
                        DefKind::Enum => "an enum",
                        DefKind::Struct => "a struct",
                        DefKind::Trait => "a trait",
                        DefKind::Fn => "a function",
                        kind => unreachable!("no lang item is a {kind:?}"),
                    }
                ),
                at,
            ),
            Self::LangName { item, at } => (
                format!(
                    "the item `@lang({})` marks is named `{}`",
                    item.marker(),
                    item.name()
                ),
                at,
            ),
            Self::LangTwice { item, at, first } => {
                notes = note("declared here", first);
                (format!("`{}` is already declared", item.name()), at)
            }
            Self::LangShape { item, at } => (
                format!(
                    "`@lang({})` marks an item of another shape: {}",
                    item.marker(),
                    item.shape()
                ),
                at,
            ),
            Self::LangMissing { item, by, at } => {
                let what = match by {
                    LangUse::Operator => "this operator calls the trait",
                    LangUse::Pattern => "a text is matched by the trait",
                    LangUse::Name => "this names the item",
                    LangUse::Checked => "`checked_from` gives the item",
                    LangUse::Range => "this range is the item",
                    LangUse::Box => "the value of a `Box` is changed by the item",
                    LangUse::Literal => "a literal with a substitution is the item",
                    LangUse::Show => "a number is shown by the item",
                    LangUse::Parse => "a number is read by the item",
                    LangUse::EntryError(Entry::Main) => {
                        "the error `main` returns is printed by the item"
                    }
                    LangUse::EntryError(Entry::Test) => {
                        "the error a test returns is printed by the item"
                    }
                    LangUse::Test => "a run of the tests calls the item",
                };
                (
                    format!(
                        "{what} marked `@lang({})`, which no package of the program declares",
                        item.marker()
                    ),
                    at,
                )
            }
            Self::LangForm { at } => (
                String::from(
                    "an item takes one `@lang(name)`, and an `impl` block of a built-in type \
                     `@lang` alone",
                ),
                at,
            ),
            Self::LangImplOfType { at } => (
                String::from(
                    "`@lang` marks a block of a built-in type: the functions of a struct, an enum \
                     or an effect are in a block with no marker",
                ),
                at,
            ),
            Self::MethodAmbiguous { at, first, second } => {
                notes = vec![
                    Note {
                        message: String::from("one trait that gives it"),
                        location: Some(first),
                    },
                    Note {
                        message: String::from("another"),
                        location: Some(second),
                    },
                ];
                let message = format!(
                    "two traits give `{}`: name the one called, `Trait.{}(value)`",
                    text(at),
                    text(at)
                );
                (message, at)
            }
            Self::MethodOwnAndTrait {
                at,
                of,
                own,
                given_by,
            } => {
                let name = text(at);
                let of_trait = program.name(given_by);
                // The type of a slice, an array or a pointer has no name before a dot.
                let own_name = match of {
                    FieldsOwner::Ty(ty)
                        if matches!(
                            program.types[ty],
                            TyKind::Array { .. } | TyKind::Slice(_) | TyKind::Ptr { .. }
                        ) =>
                    {
                        String::new()
                    }
                    FieldsOwner::Ty(ty) => format!("`{}.{name}(value)` or ", program.ty_name(ty)),
                    FieldsOwner::Def(def) | FieldsOwner::Variant { def, .. } => {
                        format!("`{}.{name}(value)` or ", program.name(def))
                    }
                };
                notes = vec![
                    Note {
                        message: String::from("the type's own"),
                        location: Some(own),
                    },
                    Note {
                        message: String::from("the trait that gives another"),
                        location: Some(program.def_location(given_by)),
                    },
                ];
                let message = format!(
                    "{} has its own `{name}`, and `{of_trait}` gives it one: name the one \
                     called, {own_name}`{of_trait}.{name}(value)`",
                    of.phrase(program)
                );
                (message, at)
            }
            Self::AssocTypeUnset { at } => (
                format!(
                    "`{}` of an impl states its type: `type {} = ...`",
                    text(at),
                    text(at)
                ),
                at,
            ),
            Self::AssocBoundInImpl { at } => (
                format!(
                    "`{0}` is bounded and marked where its trait declares it, and an impl states its \
                     type alone: `type {0} = ...`",
                    text(at)
                ),
                at,
            ),
            Self::AssocTypeSet { at } => (
                format!(
                    "each impl states the type `{}` is, and the trait none",
                    text(at)
                ),
                at,
            ),
            Self::AssocUnsized { ty, at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "{} has no size of its own, and `{}` is no such type: one that may be is \
                     declared `@unsized type`",
                    program.ty_phrase(ty),
                    text(at)
                );
                (message, at)
            }
            Self::IteratorConverted { at, iterator_at } => {
                notes = note("it is an iterator by this", iterator_at);
                let message = format!(
                    "this impl of `{}` fits an iterator, which is made one by itself: another way \
                     through its values is a method with a name",
                    text(at)
                );
                (message, at)
            }
            Self::ImplMustClose { ty, at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = format!(
                    "{} is must-close, and `{}` takes none: a trait that does is marked \
                     `@must_close`",
                    program.ty_phrase(ty),
                    text(at)
                );
                (message, at)
            }
            Self::ImplUnsized { ty, at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = format!(
                    "{} has no size of its own, and `{}` takes no such type: a trait that does \
                     is marked `@unsized`",
                    program.ty_phrase(ty),
                    text(at)
                );
                (message, at)
            }
            Self::FormatForm { at } => (
                String::from(
                    "a format is a width, `5`, the digits after a float's point, `.2`, both, \
                     `8.2`, or base 16, `x`, with a width before it or none; a number of it is at \
                     most 65535",
                ),
                at,
            ),
            Self::FormatOf { part, ty, at } => {
                let what = match part {
                    FormatPart::Width => "a width is for a number, a `bool`, a `char` and a text",
                    FormatPart::Precision => "digits after the point are for a float",
                    FormatPart::Hex => "`x` is for an integer",
                };
                (format!("{what}, and this is {}", program.ty_phrase(ty)), at)
            }
            Self::FmtField { at } => (
                String::from(
                    "a `Fmt` refers to the values of its literal and is held in no field: a \
                     `String` keeps the text",
                ),
                at,
            ),
            Self::AssocMustClose { ty, at } => (
                format!(
                    "`{}` is {}, which is must-close, and a body generic over the trait may drop \
                     it",
                    text(at),
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::TraitCycle { at } => (
                format!(
                    "`{}` is bounded by itself, through its own bounds",
                    text(at)
                ),
                at,
            ),
            Self::ImplOrphan { at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = String::from(
                    "an impl of a trait is written in the module of the trait, or of a struct or \
                     an enum its header names before any bare parameter",
                );
                (message, at)
            }
            Self::ImplParamUnused { at } => (
                format!(
                    "`{}` is a parameter of the impl that its header does not name",
                    text(at)
                ),
                at,
            ),
            Self::ImplOverlap { at, first } => {
                notes = note("the other impl", first);
                let message = format!(
                    "this impl of `{}` overlaps another: some type fits both",
                    text(at)
                );
                (message, at)
            }
            Self::ImplOfBuiltin { at } => (
                format!(
                    "this impl of `{}` fits a number or a `bool`, which has the trait \
                     from the language",
                    text(at)
                ),
                at,
            ),
            Self::ImplOfTuple { at } => (
                String::from(
                    "a tuple with fields has no traits and no methods of its own: a struct does",
                ),
                at,
            ),
            Self::ImplItemNotInTrait { at, trait_def } => {
                let what = trait_word(trait_def);
                notes = note(
                    &format!("the {what} is declared here"),
                    program.def_location(trait_def),
                );
                (format!("`{}` is no item of the {what}", text(at)), at)
            }
            Self::ImplItemMissing { at, declared } => {
                notes = note("declared here", program.def_location(declared));
                let lacks = format!("the impl lacks `{}`, which the", program.name(declared));
                // An operation has no default to speak of.
                let message = match program.operation_of(declared) {
                    Some(_) => format!("{lacks} effect declares"),
                    None => format!("{lacks} trait declares with no default"),
                };
                (message, at)
            }
            Self::ImplSignature { at, declared } => {
                notes = note("declared here", program.def_location(declared));
                let of = match program.operation_of(declared) {
                    Some(effect) => trait_word(effect),
                    None => "trait",
                };
                let message = format!(
                    "`{}` is not of the shape its {of} declares, with the impl's arguments put in",
                    text(at)
                );
                (message, at)
            }
            Self::CopyOfBuiltin { ty, at } => (
                format!(
                    "`Copy` is implemented for a struct or an enum: the language decides whether \
                     {} is copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CopyOfMustClose { ty, at } => (
                format!(
                    "{} is must-close, and a must-close value is not copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CopyField { ty, at, field_at } => {
                notes = note("this field", field_at);
                let message = format!(
                    "`Copy` is implemented where every field is copied, and {} is not",
                    program.ty_phrase(ty)
                );
                (message, at)
            }
            Self::AssocOfTwo {
                ty,
                first,
                second,
                at,
            } => (
                format!(
                    "two bounds of {} have an associated type `{}`, {} and {}, and nothing tells which is meant",
                    program.ty_phrase(ty),
                    text(at),
                    program.trait_name(first),
                    program.trait_name(second),
                ),
                at,
            ),
            Self::NoAssocType { ty, at } => (
                format!(
                    "{} has no associated type `{}` of its bounds",
                    program.ty_phrase(ty),
                    text(at)
                ),
                at,
            ),
            Self::Unmet {
                goal,
                at,
                bound_at,
                chain_start,
                chain_end,
                why,
            } => {
                for &step in
                    &program.unmet_chains[index::to_usize(chain_start)..index::to_usize(chain_end)]
                {
                    notes.push(program.step_note(step));
                }
                if let Some(bound_at) = bound_at {
                    notes.insert(
                        0,
                        Note {
                            message: String::from("required by this bound"),
                            location: Some(bound_at),
                        },
                    );
                }
                let self_ty = program.self_arg(goal);
                let ty = program.ty_phrase(self_ty);
                let of = program.trait_name(goal);
                let message = match why {
                    UnmetWhy::TooDeep => format!(
                        "finding whether {ty} implements {of} follows more than {} impls",
                        Program::SOLVE_DEPTH_MAX
                    ),
                    UnmetWhy::TooLarge => format!(
                        "finding whether {ty} implements {of} asks it of one written with more \
                         than {NODES_MAX} types",
                    ),
                    UnmetWhy::Uses(effect) => format!(
                        "a closure that uses `{}` does not implement {of}: an operation of the \
                         effect changes what implements it",
                        program.name(effect)
                    ),
                    UnmetWhy::Narrow => format!(
                        "{ty} implements {of} for one reference alone, and a bound that writes a \
                         reference asks it of any"
                    ),
                    UnmetWhy::Open => format!(
                        "whether {ty} implements {of} is not known here: which fields it has, its \
                         arguments say"
                    ),
                    UnmetWhy::MustClose => format!(
                        "{ty} does not implement {of}: a parameter of the impl is given a \
                         must-close type, and is not marked `@must_close`"
                    ),
                    UnmetWhy::Absent => {
                        let is_thread = program.lang.item_of(goal.def);
                        let is_thread = is_thread.and_then(LangItem::thread_trait).is_some();
                        // What such a type hides, it says itself.
                        let says = match program.types[self_ty] {
                            TyKind::Fn(_) | TyKind::Dyn(_) if is_thread => {
                                format!(", as it does not end with `+ {}`", program.name(goal.def))
                            }
                            _ => String::new(),
                        };
                        format!("{ty} does not implement {of}{says}")
                    }
                };
                (message, at)
            }
            Self::ImplUnsafe { at } => (
                String::from("an `unsafe impl` is of an `unsafe trait` alone"),
                at,
            ),
            Self::ImplSafe { trait_def, at } => (
                format!(
                    "`{}` is an `unsafe trait`, implemented by an `unsafe impl`: no check finds that \
                     what it asks holds",
                    program.name(trait_def)
                ),
                at,
            ),
            Self::ThreadImplOfBuiltin { ty, at } => (
                format!(
                    "`Send` and `Sync` are implemented for a struct or an enum: what {} holds \
                     says whether it is so",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NoThreadMark { at } => (
                String::from("a `fn` or a `dyn` type ends with `+ Send` and `+ Sync` alone"),
                at,
            ),
            Self::DependencyNamesModule { at, module } => {
                let file = program.files()[program.module(module).file()].name();
                let message = format!(
                    "the dependency `{}` has the name the module in `{file}` starts with",
                    text(at)
                );
                (message, at)
            }
            Self::SharesModuleName { at, module } => {
                let file = program.files()[program.module(module).file()].name();
                (format!("`{}` is also the module in `{file}`", text(at)), at)
            }
            Self::UnresolvedPath { at } => (String::from("no module or item is at this path"), at),
            Self::Unresolved { at } => (format!("`{}` is not declared", text(at)), at),
            Self::Unseen { at, declared, seen } => {
                notes = note("declared here", declared);
                let message = format!("`{}` {}", text(at), private_to(program, seen));
                (message, at)
            }
            Self::NotKnownThere {
                at,
                declared,
                needed,
            } => {
                notes = note("declared here", declared);
                let needed = program.conditions.text(needed);
                (
                    format!(
                        "`{}` is there only where `{needed}` holds, which is not known here",
                        text(at)
                    ),
                    at,
                )
            }
            Self::WhenOfPart { at } => (
                String::from(
                    "an impl of a trait is there where the trait and the type are, and an item of a \
                     trait where the trait is: none takes a condition",
                ),
                at,
            ),
            Self::WhenOfLanguage { at } => (
                format!(
                    "`{}` is there in every build, as the language names it, and takes no \
                     condition",
                    text(at)
                ),
                at,
            ),
            Self::WhenOfDefault { at } => (
                String::from(
                    "the default of an effect is there wherever the effect is: its type takes no \
                     condition of its own",
                ),
                at,
            ),
            Self::UnseenField {
                name,
                at,
                declared,
                seen,
            } => {
                notes = note("declared here", declared);
                let private = private_to(program, seen);
                (format!("the field `{}` {private}", symbol(name)), at)
            }
            Self::SeenByFewer {
                at,
                declared,
                seen,
                audience,
            } => {
                notes = note("declared here", declared);
                let message = format!(
                    "`{}` {}, and {} names it",
                    text(at),
                    private_to(program, seen),
                    match audience {
                        Audience::Module => unreachable!("a module's own names whatever it sees"),
                        Audience::Under(_) => "what is `pub(parent)`",
                        Audience::Package => "what is `pub`",
                        Audience::Everyone => "what is `export`",
                    }
                );
                (message, at)
            }
            Self::ParentAtTop { at } => (
                String::from("no module is above this one, so `pub(parent)` is `pub`: write that"),
                at,
            ),
            Self::SelfOutsideImpl { at } => (
                String::from("`Self` is the type of an `impl` block, and this is in none"),
                at,
            ),
            Self::Receiver { at } => (
                String::from(
                    "`self` is a method's first parameter, and a `Self`, a `&Self` or a \
                     `&mut Self`",
                ),
                at,
            ),
            Self::NoMethod { of, at } => (
                format!("{} has no method `{}`", of.phrase(program), text(at)),
                at,
            ),
            Self::NoReceiver { at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "`{}` takes no `self`: it is called on the type, and on no value",
                    text(at)
                );
                (message, at)
            }
            Self::ImplElsewhere { at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "the functions of a type or an effect are written in the module that declares \
                     it, and `{}` is declared in another",
                    text(at)
                );
                (message, at)
            }
            Self::ImplBuiltin { ty, at } => (
                format!(
                    "{} takes a method through a trait alone: an `impl` block with no trait is \
                     for a struct of its own module",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ExternInImpl { at } => (
                String::from(
                    "an `impl` block holds no external function: the function's name is its C \
                     symbol, which its type's would not be part of",
                ),
                at,
            ),
            Self::Expected { what, at } => {
                let what = match what {
                    Expected::Type => "a type",
                    Expected::Value => "a value",
                    Expected::Function => "a function",
                    Expected::Trait => "a trait",
                    Expected::Effect => "an effect",
                    Expected::TraitOrEffect => "a trait or an effect",
                };
                (format!("expected {what}"), at)
            }
            Self::Mismatch {
                expected,
                found,
                at,
            } => {
                let mut phrases = [expected, found].map(|ty| program.ty_phrase(ty));
                // Two types that read the same name types of one name: their modules tell
                // them apart.
                if phrases[0] == phrases[1] {
                    phrases = [expected, found].map(|ty| format!("`{}`", program.ty_path(ty)));
                }
                let [expected, found] = phrases;
                let text = if expected == found {
                    // What parts them is not written: whose the regions of a `fn`'s result and of
                    // its parameters are.
                    format!(
                        "expected {expected}, found one that reads the same, of another `fn`: a \
                         reference that a `fn` type writes is of each call alone, and one that a \
                         type parameter stands for is the same at every call",
                    )
                } else {
                    format!("expected {expected}, found {found}")
                };
                (text, at)
            }
            Self::LiteralWithoutType { at } => (
                String::from(
                    "a number needs a type here: a suffix, as `5_i32`, or a place that states one",
                ),
                at,
            ),
            Self::LiteralOutOfRange { ty, at } => (format!("this number does not fit `{ty}`"), at),
            Self::Operand { ty, at } => (
                format!("this operator does not take {}", program.ty_phrase(ty)),
                at,
            ),
            Self::NotMutable { name, at, declared } => {
                notes = note("declared here", declared);
                (format!("`{}` is not declared `mut`", symbol(name)), at)
            }
            Self::ComptimeChanged { at } => (
                format!(
                    "`{0}` is known at compile time and never changes: `mut copy = {0}` makes a \
                     value that does",
                    text(at)
                ),
                at,
            ),
            Self::NotAPlace { at } => (String::from("this cannot be assigned to"), at),
            Self::BehindShared { through, at } => (
                String::from(match through {
                    Through::Reference => {
                        "this is behind a `&`, and only a `&mut` changes what it refers to"
                    }
                    Through::Pointer => {
                        "this is behind a `*T`, and only a `*mut T` changes what it points to"
                    }
                }),
                at,
            ),
            Self::NotCopyable { ty, at } => (
                format!(
                    "{} is not copyable: `.move()` gives it away",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOutOfReference { through, at } => (
                format!(
                    "this is behind {}, and what is not copyable is not moved out of one",
                    through.phrase()
                ),
                at,
            ),
            Self::MoveOutOfIndex { at } => (
                String::from(
                    "this is a value of an array, and what is not copyable is not moved out of \
                     one",
                ),
                at,
            ),
            Self::GuardTakes { name, at } => (
                format!(
                    "a guard reads what its arm binds, and `{0}` is taken here: it is the arm's once \
                     the guard holds",
                    symbol(name)
                ),
                at,
            ),
            Self::GuardChanges { name, at } => (
                format!(
                    "a guard reads what its arm binds, and `{}` is changed here",
                    symbol(name)
                ),
                at,
            ),
            Self::EndOfIndex { at } => (
                String::from("a value of an array is not ended by itself: the array is"),
                at,
            ),
            Self::DynValue { ty, at } => (
                format!(
                    "{} is reached through a reference alone, and a function that takes `self` \
                     by value is not called through one",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOutOfCapture { name, why, at } => {
                let name = &program.symbols[name];
                let message = match why {
                    CaptureWhy::ByReference => format!(
                        "the closure captures `{name}` by reference, and what is not copyable is \
                         not moved out of one: `move` captures it by value"
                    ),
                    CaptureWhy::CalledAgain => format!(
                        "the closure moves `{name}` out, so it is called once: it is taken as \
                         `fn`, not `&fn` or `&mut fn`"
                    ),
                };
                (message, at)
            }
            Self::ClosureChanges { name, at } => (
                format!(
                    "the closure changes `{}`, and is taken as `&fn`, which changes nothing: \
                     `&mut fn` does",
                    &program.symbols[name]
                ),
                at,
            ),
            Self::ClosureParams {
                expected,
                found,
                at,
            } => {
                let parameters = if found == 1 {
                    "parameter"
                } else {
                    "parameters"
                };
                (
                    format!(
                        "the closure takes {found} {parameters} where its `fn` takes {expected}"
                    ),
                    at,
                )
            }
            Self::ClosureResult { at } => (
                String::from(
                    "this leaves the closure with an error or a `None`, and nothing states yet what \
                     the closure returns: the place that takes what its call gives does, as \
                     `let x: Result[i32, Error] = ...`",
                ),
                at,
            ),
            Self::CaptureMustClose { ty, at } => (
                format!(
                    "{} is must-close, and a closure that takes it may never be called: it is \
                         lent to the closure, or given as an argument of its call",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotDynCompatible {
                dyn_def,
                function,
                why,
                at,
            } => {
                notes = note("declared here", program.def_location(function));
                let does = match why {
                    DynWhy::Generic => "has parameters of its own",
                    DynWhy::NoSelf => "takes no `self`",
                    DynWhy::SelfType => "names `Self` past its `self`",
                    DynWhy::Effect => "uses an effect with no `dyn`, compiled for each",
                };
                let message = format!(
                    "`dyn {}` calls its trait's functions through a table, and `{}` {does}",
                    program.name(dyn_def),
                    program.def_path(function)
                );
                (message, at)
            }
            Self::SliceValue { at } => (
                String::from("a slice is reached through a reference alone, as `&a[i..j]`"),
                at,
            ),
            Self::IndexArgs { at } => (
                String::from(
                    "an array is indexed by one position, as `a[i]`, or one range, as `a[i..j]`",
                ),
                at,
            ),
            Self::NotIndexable { ty, at } => (
                format!(
                    "{} is no array or slice, and has no values to index",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::EmptyArray { at } => (
                String::from(
                    "nothing states the type of this array's values: state it, as \
                     `let a: Array[u8, 0] = []`",
                ),
                at,
            ),
            Self::EndBehindReference { through, at } => (
                format!(
                    "`.move()` and `.drop()` end a place, and this one is behind {}",
                    through.phrase()
                ),
                at,
            ),
            Self::MoveOfValue { at } => (
                String::from("this value is in no place, and is given away without `.move()`"),
                at,
            ),
            Self::UseAfterMove { at, moved } => {
                let how = if at == moved {
                    "moved here, in an earlier turn of the loop"
                } else {
                    "moved here"
                };
                notes = note(how, moved);
                let message = format!("`{}` was moved, and holds no value here", text(moved));
                (message, at)
            }
            Self::NoField { of, name, at } => (
                format!("{} has no field `{}`", of.phrase(program), symbol(name)),
                at,
            ),
            Self::MissingField { name, at } => {
                (format!("the field `{}` is missing", symbol(name)), at)
            }
            Self::MutOfReference { ty, at } => (
                format!(
                    "the pattern binds this name as a `{}` to a part of what it matches, and takes \
                     no `mut` there",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::SetTwice { name, at } => {
                (format!("the field `{}` is written twice", symbol(name)), at)
            }
            Self::PayloadForm { at } => (
                String::from(
                    "the pattern of a loop's variant takes one name for all it holds, as `v(a)`",
                ),
                at,
            ),
            Self::PayloadInOr { at } => (
                format!(
                    "`{}` stands for all that one variant holds, and the sides of `|` bind the \
                     same names",
                    text(at)
                ),
                at,
            ),
            Self::PayloadAlone { at } => (
                format!(
                    "`{0}` is no value: it stands for all that a variant holds, read by \
                     `{0}.get(f)` and `{0}.field(name)`",
                    text(at)
                ),
                at,
            ),
            Self::ComptimeFields { at } => (
                String::from(
                    "a `comptime` block in parentheses holds the fields of a struct's or a \
                     variant's value, and what a function takes has no names: a value picked by \
                     one is put in parentheses of its own",
                ),
                at,
            ),
            Self::UnlabeledField { at } => (
                String::from(
                    "each field is written with its name, as `x: 0`, and `x:` is short for `x: x`",
                ),
                at,
            ),
            Self::RestOutsidePattern { at } => (
                String::from("`..` stands for the fields a pattern leaves out, and this is none"),
                at,
            ),
            Self::RestNotLast { at } => (
                String::from("`..` stands last, after the fields the pattern names"),
                at,
            ),
            Self::NotFallible {
                form,
                is_other,
                ty,
                at,
            } => {
                let takes = match form {
                    FallibleForm::Try => "an `Option` or a `Result`",
                    FallibleForm::Else => "an `Option`",
                    FallibleForm::Catch => "a `Result`",
                };
                let instead = match form {
                    FallibleForm::Else if is_other => ", which `catch _ { ... }` takes",
                    FallibleForm::Catch if is_other => ", which `else` takes",
                    _ => "",
                };
                let message = format!(
                    "{} takes {takes}, and this is {}{instead}",
                    form.text(),
                    program.ty_phrase(ty)
                );
                (message, at)
            }
            Self::ConvertedNotNumber { function, ty, at } => (
                format!(
                    "{} converts a number, and this is {}",
                    function.text(),
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CharNotOfInteger { ty, at } => (
                format!(
                    "a `char` is made of its number, an integer, and this is {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ConvertedChar { at } => (
                String::from("a `char` becomes a number by `u32.from` alone"),
                at,
            ),
            Self::WrappingFloat { ty, at } => (
                format!(
                    "`wrapping_from` keeps the low bits of an integer, and {} is a float",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotIterable { ty, at } => (
                format!(
                    "`for` takes a range of integers, a reference to an array or a slice, or a \
                     value whose type implements `Iterator` or `IntoIterator`, and this is {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::FailOutsideResult { at } => (
                String::from("`fail` returns an error, and what it leaves returns no `Result`"),
                at,
            ),
            Self::TryReturn { item, at } => {
                let message = match item {
                    LangItem::Result => {
                        "`?` on a `Result` returns its error, and what it leaves returns no `Result`"
                    }
                    _ => {
                        "`?` on an `Option` returns its `None`, and what it leaves returns no `Option`"
                    }
                };
                (String::from(message), at)
            }
            Self::ErrorDropped { ty, at } => (
                format!(
                    "`catch _` drops the error, and {} is must-close: `catch e` names it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ErrReturned { at } => (
                String::from("an error is returned by `fail`, as `fail e` in place of `Err(e)`"),
                at,
            ),
            Self::LabeledVariant { at } => (
                String::from("a variant of one field is written without its name, as `Some(x)`"),
                at,
            ),
            Self::LabeledArgument { at } => {
                (String::from("a call does not name its arguments"), at)
            }
            Self::ArgumentCount {
                expected,
                found,
                at,
            } => {
                let arguments = if expected == 1 {
                    "argument"
                } else {
                    "arguments"
                };
                (
                    format!("expected {expected} {arguments}, found {found}"),
                    at,
                )
            }
            Self::ArgumentCountLeast { least, found, at } => {
                let arguments = if least == 1 { "argument" } else { "arguments" };
                (
                    format!("expected at least {least} {arguments}, found {found}"),
                    at,
                )
            }
            Self::CopyOfDestroyed { ty, at } => (
                format!(
                    "{} has a destructor, so it is not copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DestroyOfBuiltin { ty, at } => (
                format!(
                    "a destructor is a struct's or an enum's, not {}'s",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DestroyOfMustClose { ty, at } => (
                format!(
                    "{} is must-close, so it has no destructor: it is closed by a call written for it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOutOfDestroyed { ty, at } => (
                format!(
                    "{} has a destructor, which runs on the whole value, so no part of it is moved out",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DestroyCalled { at } => (
                String::from(
                    "a destructor is not called by its name: it runs where the value ends, as at `.drop()`",
                ),
                at,
            ),
            Self::LayoutMarker { at } => (
                String::from("the one layout a marker names is C's: `@layout(c)`"),
                at,
            ),
            Self::LayoutOfEnum { at } => (
                String::from("an enum's layout is the compiler's: `@layout(c)` marks a struct"),
                at,
            ),
            Self::LayoutField { at } => (
                String::from(
                    "a field of a `@layout(c)` struct is a number, `bool`, a raw pointer, an array of them or a `@layout(c)` struct",
                ),
                at,
            ),
            Self::VariadicOwn { at } => (
                String::from("only an `extern` function takes more arguments, past `...`"),
                at,
            ),
            Self::VariadicType { ty, at } => (
                format!(
                    "an argument past `...` is an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64` or a raw pointer, not {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::UnusedResult { at } => (
                String::from("this value is not used: `.drop()` discards it"),
                at,
            ),
            Self::LeaveUnrolled { at } => (
                format!(
                    "`{}` does not leave a `comptime for`, which is unrolled as the program is \
                     compiled",
                    text(at)
                ),
                at,
            ),
            Self::ComptimeFor { at } => (
                String::from(
                    "a `comptime for` goes through the `fields` or the `variants` of a type",
                ),
                at,
            ),
            Self::TooManyTurns { max, at } => (
                format!("the `comptime for` loops of one body take more than {max} turns"),
                at,
            ),
            Self::FieldsUnknown { ty, at } => (
                format!(
                    "which fields `{}` has is known once each of its arguments is",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::ShapeCycle { ty, at } => (
                format!(
                    "which fields `{}` has hangs on its own fields",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::DerivedOfNothing { at } => (
                String::from(
                    "`comptime` in a struct's body asks something of its generic parameters, and \
                     this one has none",
                ),
                at,
            ),
            Self::DerivedName { at } => (
                String::from(
                    "a field is named by a name, or by the `name` of a type's field or variant",
                ),
                at,
            ),
            Self::DerivedTwice { name, at, first } => {
                notes = note("declared here", first);
                (
                    format!("the field `{}` is declared twice", symbol(name)),
                    at,
                )
            }
            Self::MarkerUnknown { at } => (
                format!(
                    "the compiler has no marker `{}` here, and one of the program's own is a \
                     struct, named with a capital",
                    text(at)
                ),
                at,
            ),
            Self::ExactAlready { at } => (
                String::from(
                    "the parameter is exact with no `@exact`: a field has it behind a `&mut` or a \
                     `*mut`, in a `fn` that takes it or in a `dyn`, or no field uses it",
                ),
                at,
            ),
            Self::ExactPlace { at } => (
                String::from("`@exact` stands on a type parameter of a struct or an enum"),
                at,
            ),
            Self::HintPlace { at } => (
                format!(
                    "`{}` hints how fast a function should be, and stands on one with a body",
                    text(at)
                ),
                at,
            ),
            Self::TestMarker { at } => (String::from("a test takes no marker"), at),
            Self::TestPlace { at } => (
                String::from("a test stands in a module, and in no other item"),
                at,
            ),
            Self::WrittenTwice { at, first } => {
                notes = note("the first is here", first);
                (format!("`{}` is written twice", text(at)), at)
            }
            Self::DeprecatedForm { at } => (
                String::from(
                    "`@deprecated` takes one text, which says what to use and has no `${}`: \
                     `@deprecated(\"use `push`\")`",
                ),
                at,
            ),
            Self::DeprecatedPlace { at } => (
                String::from(
                    "`@deprecated` stands on what the package names: a function, a type, a trait, \
                     an effect, a `comptime` binding of a module, a field or a variant",
                ),
                at,
            ),
            Self::MarkerForm { at } => (
                String::from("a marker is a value of a struct: `@Range(min: 0, max: 100)`"),
                at,
            ),
            Self::MarkerTwice { ty, at, first } => {
                notes = note("the first is here", first);
                (
                    format!("two markers of the type `{}`", program.ty_name(ty)),
                    at,
                )
            }
            Self::NoMarker { ty, at } => (
                format!(
                    "there is no marker of the type `{}` here: `has` asks whether there is",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::FieldsOfEnum { ty, at } => (
                format!(
                    "`{}` is an enum: which fields a value of it has, its variant says",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::NoReflection { what, at } => (
                format!(
                    "{} has no `{}`: {}",
                    match what {
                        Reflecting::Type => "a type",
                        Reflecting::Field => "a field of a type",
                        Reflecting::Variant => "a variant of a type",
                        Reflecting::List => "a list of fields or of variants",
                    },
                    text(at),
                    match what {
                        Reflecting::Type => {
                            "`name`, `fields`, `variants`, `is_copy`, `is_enum` and `is_number` are \
                             read of one"
                        }
                        Reflecting::Field => "`name` and `type` are read of one",
                        Reflecting::Variant => "`name`, `index` and `fields` are read of one",
                        Reflecting::List => {
                            "`len()` counts one, and a `comptime for` goes through it"
                        }
                    }
                ),
                at,
            ),
            Self::GetOfOther { of, found, at } => (
                format!(
                    "this reads a field of `{}`, and the value is {}: `field` reads one by its \
                     name",
                    of.name(program),
                    match found {
                        FieldsIn::Type(ty) => program.ty_phrase(ty),
                        FieldsIn::Variant { .. } => format!("of `{}`", found.name(program)),
                    }
                ),
                at,
            ),
            Self::FieldNameUnknown { at } => (
                String::from(
                    "`field` takes a name known as the program is compiled, as a field's `name`",
                ),
                at,
            ),
            Self::OutsideLoop { at } => (format!("`{}` is outside a loop", text(at)), at),
            Self::UnsafeRefused { at } => (
                String::from(
                    "this package does not allow unsafe code: its manifest has no `unsafe = true`",
                ),
                at,
            ),
            Self::UnsafeCall { at } => (
                String::from("an `unsafe fn` is called in an `unsafe` block"),
                at,
            ),
            Self::UnsafeDeref { at } => (
                String::from("what a pointer points to is read and written in an `unsafe` block"),
                at,
            ),
            Self::UnsafeFnValue { at } => (
                String::from(
                    "an `unsafe fn` is no value of a `fn` type, which is called outside an \
                     `unsafe` block",
                ),
                at,
            ),
            Self::ImplSafety {
                declared,
                at,
                declared_at,
            } => {
                notes = note("declared here", declared_at);
                let message = match declared {
                    Safety::Unsafe => {
                        "the trait declares this an `unsafe fn`, and the impl \
                                       writes it `fn`"
                    }
                    Safety::Safe => {
                        "the trait declares this a `fn`, and the impl writes it \
                                     `unsafe fn`"
                    }
                };
                (String::from(message), at)
            }
            Self::UnknownIntrinsic { at } => (
                format!(
                    "the compiler supplies no function `{}` here: `@intrinsic` marks one it does",
                    text(at)
                ),
                at,
            ),
            Self::IntrinsicShape { intrinsic, at } => (
                format!(
                    "the compiler supplies `{}` as `{}`",
                    text(at),
                    intrinsic.form()
                ),
                at,
            ),
            Self::IntrinsicBody { at } => (
                String::from(
                    "a function marked `@intrinsic` has no body: the compiler supplies it",
                ),
                at,
            ),
            Self::SafeExtern { at } => (
                String::from("an external function is written `unsafe extern fn`"),
                at,
            ),
            Self::MissingBody { at } => (String::from("this function has no body"), at),
            Self::ExternBody { at } => (String::from("an `extern` function has no body"), at),
            Self::Cycle { def, at } => (
                format!(
                    "this field makes `{}` hold itself",
                    symbol(program.defs[def].name)
                ),
                at,
            ),
            Self::TooLarge { at } => (
                format!(
                    "`{}` is too large: a value has less than 2^63 bytes",
                    text(at)
                ),
                at,
            ),
            Self::ValueTooLarge { ty, at } => (
                format!(
                    "this function holds a value of {}, which is too large: a value has less \
                     than 2^63 bytes",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ExternType { at } => (
                String::from(
                    "an `extern` function takes and returns only numbers, `bool` and raw pointers",
                ),
                at,
            ),
            Self::LentConflict { at, access, lent } => {
                notes = note("lent here", lent.at);
                let does = match access {
                    Access::Read => "reads it",
                    Access::Assign => "assigns to it",
                    Access::Lend => "lends it",
                    Access::LendMut => "lends it as `&mut`",
                    Access::Move => "moves it",
                    Access::Destroy => "runs a destructor, which may change it",
                };
                let message = format!(
                    "{} is lent{}, and the loan is still used: this {does}",
                    lent_place(lent),
                    lent_as(lent),
                );
                (message, at)
            }
            Self::EndedWhileLent {
                lent,
                ended,
                outlived,
                uncopied,
            } => {
                let place = lent_place(lent);
                let message = match outlived {
                    Outlived::Use => format!("{place} ends while a reference to it is still used"),
                    Outlived::Result => {
                        format!("the result refers to {place}, which ends with the call")
                    }
                };
                notes = match ended {
                    Ended::Scope { at } => note("it ends here", at),
                    Ended::Statement { at } => {
                        note("a value in no place ends with its statement", at)
                    }
                };
                if let Some(ty) = uncopied {
                    notes.push(Note {
                        message: format!(
                            "a constant lives as long as the program where its type is `Copy`, \
                             and {} is not",
                            program.ty_phrase(ty)
                        ),
                        location: None,
                    });
                }
                (message, lent.at)
            }
            Self::OutlivesOwner {
                at,
                stored,
                owner,
                by,
            } => {
                let (kind, body) = match by {
                    StoredBy::Function => ("signature", "function"),
                    StoredBy::Closure => ("`fn` type", "closure"),
                };
                (
                    format!(
                        "a reference from `{}` is stored in what `{}` reaches, which no {kind} \
                         can show: the {body} returns a new value instead",
                        symbol(stored),
                        symbol(owner)
                    ),
                    at,
                )
            }
            Self::UnsizedAssigned { ty, at } => (
                format!(
                    "a `{}` behind a reference is not replaced: how much it takes there is not known",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::ResultSource {
                at,
                from,
                rule,
                can_name,
            } => {
                let rule = match rule {
                    ResultRule::Params => {
                        "a function's result depends on its one parameter that holds a reference"
                    }
                    ResultRule::SelfBorrow => "a method's result depends on `self` alone",
                    ResultRule::From => "a result with a `from` depends on what that names alone",
                    ResultRule::Static => "`from static` says that it refers to nothing lent",
                    ResultRule::Closure => {
                        "a closure's result depends on what its `fn` type says alone"
                    }
                    ResultRule::SelfInner => {
                        "the result of a method that takes `self` by value depends on what that \
                         refers to alone"
                    }
                    ResultRule::Assoc => {
                        "a trait's associated type depends on what `self` and the trait's \
                         arguments refer to alone"
                    }
                    ResultRule::Param => {
                        "what a result holds of a type parameter comes from the values given of \
                         that type alone"
                    }
                    ResultRule::Unseen => {
                        "the trait's signature, which a caller goes by, does not show that"
                    }
                    ResultRule::Operation => {
                        "an operation's result depends on its one other parameter that holds a \
                         reference"
                    }
                    ResultRule::Given => {
                        "what a closure gives for a type parameter depends on what it captures \
                         by reference alone"
                    }
                    ResultRule::Constant => {
                        "a result with no parameter that holds a reference refers to the program's \
                         constant data alone"
                    }
                };
                (
                    format!(
                        "the result refers to `{}`, and {rule}{}",
                        symbol(from),
                        if can_name {
                            ", unless `from` after its type names others"
                        } else {
                            ""
                        }
                    ),
                    at,
                )
            }
            Self::SeveralSources {
                file,
                params,
                ret,
                sources,
            } => {
                let ast = &program.asts[file];
                let written = ast.list(params);
                let sources = &program.result_sources[sources];
                let mut names = String::new();
                for (place, source) in sources.iter().enumerate() {
                    let param = written[index::to_usize(source.param())];
                    let at = match ast.node(param) {
                        Node::Param { name, .. } => program.token_location(file, name),
                        // One of a `fn` type, which has no name yet.
                        _ => program.node_location(file, param),
                    };
                    names += match sources.len() - place {
                        _ if place == 0 => "",
                        1 => " or ",
                        _ => ", ",
                    };
                    names = names + "`" + text(at) + "`";
                    notes.extend(note("one that it may borrow from", at));
                }
                (
                    format!("the result may borrow from {names}: `from` after its type says which"),
                    program.node_location(file, ret),
                )
            }
            Self::From { why, at } => (
                match why {
                    FromWhy::NoParam(name) => {
                        format!("the function has no parameter `{}`", symbol(name))
                    }
                    FromWhy::NoResult => String::from(
                        "the type of the result writes no reference, so it borrows from nothing",
                    ),
                    FromWhy::NoReference(ty) => format!(
                        "`{}` holds no reference for the result to borrow from",
                        program.ty_name(ty)
                    ),
                    FromWhy::Implementation => String::from(
                        "an operation's result borrows nothing from the implementation, which the \
                         next operation may change",
                    ),
                    FromWhy::Effect(effect) => format!(
                        "nothing refers to the implementation of `{}`, which its next operation may \
                         change",
                        program.name(effect)
                    ),
                    FromWhy::InnerEffect(effect) => format!(
                        "`inner` names what a parameter refers to, and `{}` is an effect",
                        program.name(effect)
                    ),
                    FromWhy::InnerByValue(name) => format!(
                        "`{}` is given by value, and lends what it refers to with no `inner`",
                        symbol(name)
                    ),
                    FromWhy::StaticBeside => String::from(
                        "`static` stands alone: a result that borrows from a parameter may refer to \
                         the program's constant data as well",
                    ),
                    FromWhy::Known => String::from(
                        "a result with no `from` borrows from the same, so none is written",
                    ),
                    FromWhy::Unnamed => String::from(
                        "a parameter of a `fn` type has a name only for `from` to name it",
                    ),
                },
                at,
            ),
            Self::FnGivesArgument { function, at } => (
                format!(
                    "the result of `{}` refers to what it is given, and what a `fn` gives for a \
                     type parameter holds none of its own arguments",
                    symbol(program.defs[function].name),
                ),
                at,
            ),
            Self::EntrySignature { entry, at } => (
                format!(
                    "{entry} takes the heap, `heap: Heap`, or nothing, and returns {}",
                    match entry {
                        Entry::Main => "nothing, a `u8` or a `Result` of either",
                        Entry::Test => "nothing or a `Result` of nothing",
                    }
                ),
                at,
            ),
            Self::EntryErrorHidden { entry, ty, at } => (
                format!(
                    "the error {entry} returns is printed, and {} has no impl of `Show`",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::EntryErrorKept { entry, ty, at } => (
                format!(
                    "the error {entry} returns is dropped once it is printed, and {} is must-close",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::PubInVariant { at } => (
                String::from("a variant's fields are seen wherever its enum is, and take no `pub`"),
                at,
            ),
            Self::VariantForm { of, at } => {
                let form = match of {
                    FieldsOwner::Ty(_) | FieldsOwner::Def(_) => {
                        "is a struct, written with its fields in `()`"
                    }
                    FieldsOwner::Variant { def, variant } => {
                        if program.variants(def)[index::to_usize(variant)]
                            .fields
                            .is_empty()
                        {
                            "has no fields, and is written with no `()`"
                        } else {
                            "has fields, which a value of it sets, as a struct's"
                        }
                    }
                };
                (format!("{} {form}", of.phrase(program)), at)
            }
            Self::NoVariant { def, at } => (
                format!("`{}` has no variant `{}`", program.item_name(def), text(at)),
                at,
            ),
            Self::MoveInPattern { ty, at } => (
                format!(
                    "{} is not copyable, and is taken out only of a value given with `.move()`",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NonExhaustive { missing, grows, at } => {
                notes = grown(grows);
                (
                    format!("this `match` does not cover `{}`", symbol(missing)),
                    at,
                )
            }
            Self::Refutable { missing, grows, at } => {
                notes = grown(grows);
                let message = format!(
                    "a pattern of `let` or `for` matches every value, and this one does not match `{}`",
                    symbol(missing)
                );
                (message, at)
            }
            Self::ArmPatterns {
                expected,
                found,
                at,
            } => (
                format!(
                    "an arm has a pattern for each value matched: {expected}, and this one has \
                     {found}"
                ),
                at,
            ),
            Self::VariantOfNoEnum { ty, at } => (
                format!(
                    "this names a variant of what is matched, which is {}, and no enum",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::VariantOutOfPattern { at } => (
                format!(
                    "`{}` leaves out the enum, as a pattern alone may: a value is written with it, as \
                     `Shape.Circle`",
                    text(at)
                ),
                at,
            ),
            Self::NonExhaustiveMarker { at } => (
                String::from(
                    "`@non_exhaustive` marks an `export enum`, whose variants other packages match",
                ),
                at,
            ),
            Self::AlwaysMatches { at } => (
                String::from("every value matches this pattern, so `is` tests nothing"),
                at,
            ),
            Self::BoundUnread { at } => (
                format!(
                    "nothing can read `{}` here: what `is` binds holds after `&&`, and in what an \
                     `if` or a `while` guards",
                    text(at)
                ),
                at,
            ),
            Self::ComptimeArmBinds { at } => (
                format!(
                    "`{}` would be a new name here, and an arm of a `comptime match` binds none",
                    text(at)
                ),
                at,
            ),
            Self::Unreachable { at, covered } => {
                notes = note("every value it matches is matched here", covered);
                (String::from("no value reaches this pattern"), at)
            }
            Self::OrBinding { name, differs, at } => {
                let name = symbol(name);
                let message = match differs {
                    OrDiffers::Missing => {
                        format!("the first side of `|` binds `{name}`, and this one does not")
                    }
                    OrDiffers::Extra => {
                        format!("this side of `|` binds `{name}`, and the first does not")
                    }
                    OrDiffers::Mutability => {
                        format!("the sides of `|` bind `{name}` as `mut` and not")
                    }
                };
                (message, at)
            }
            Self::PatternTooComplex { at } => (
                String::from("these patterns have too many cases to check"),
                at,
            ),
            Self::DropMustClose { ty, at } => (
                format!(
                    "{} is must-close: it ends by being closed, and `.drop()` does not close it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotClosed { name, at } => {
                let what = match name {
                    Some(name) => format!("`{}`", symbol(name)),
                    None => String::from("this value"),
                };
                (
                    format!("{what} is must-close, and is neither closed nor passed on here"),
                    at,
                )
            }
            Self::TuplePattern { ty, at } => (
                format!(
                    "{} is no tuple, and this pattern matches one",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DeferForm { at } => (String::from("`defer` takes a call"), at),
            Self::EffectForm { why, at } => (
                String::from(match why {
                    EffectFormWhy::Extern => {
                        "an external function is passed no implementation, and names its effect \
                         alone, as `uses Out`"
                    }
                    EffectFormWhy::FnTy => {
                        "the effect of a `fn` type is a `dyn`, `uses dyn Out`, as its code is \
                         reached through a table"
                    }
                }),
                at,
            ),
            Self::EffectTwice { at } => (String::from("this effect is already in the list"), at),
            Self::OperationForm { why, at } => (
                String::from(match why {
                    OperationWhy::NoSelf => "an operation of an effect takes `self`",
                    OperationWhy::ByValue => {
                        "an operation of an effect takes `self` by reference, as the \
                         implementation is there for the next one"
                    }
                    OperationWhy::Generic => {
                        "an operation of an effect takes no generic parameters, as a table holds \
                         one function for it"
                    }
                    OperationWhy::SelfType => {
                        "an operation of an effect names `Self` in its `self` alone, as whoever \
                         calls it does not know the implementation"
                    }
                    OperationWhy::Body => {
                        "an operation of an effect has no body: each implementation gives its own"
                    }
                    OperationWhy::Uses => "an operation of an effect declares no effect",
                }),
                at,
            ),
            Self::EffectBlock { why, at } => (
                String::from(match why {
                    EffectBlockWhy::Generic => {
                        "an `impl` block of an effect takes no generic parameters: each of its \
                         functions has its own"
                    }
                    EffectBlockWhy::SelfName => {
                        "an `impl` block of an effect has no `Self`: a function that takes one is \
                         an operation, which the effect declares"
                    }
                }),
                at,
            ),
            Self::EffectDyn { effect, why, at } => {
                let effect = program.name(effect);
                let message = match why {
                    EffectDynWhy::Changed => format!(
                        "an operation of `{effect}` changes its implementation, so nothing refers \
                         to one beside the effect"
                    ),
                    EffectDynWhy::Behind => format!(
                        "`dyn {effect}` stands behind a `&`, as what is in force for an effect is \
                         lent"
                    ),
                    EffectDynWhy::Marked => {
                        format!("`dyn {effect}` is `Send` and `Sync` with no mark")
                    }
                };
                (message, at)
            }
            Self::DefaultForm { at } => (
                String::from(
                    "`@default` marks an impl of an effect for a struct with no fields and no \
                     generic parameters, which a program starts with",
                ),
                at,
            ),
            Self::DefaultTwice { at, first } => {
                notes = note("the first is here", first);
                (
                    String::from("the effect already has a default implementation"),
                    at,
                )
            }
            Self::EffectUndeclared {
                effect,
                callee,
                user,
                at,
            } => {
                let callee = match callee {
                    EffectCallee::Function(callee) => format!("`{}`", program.item_name(callee)),
                    EffectCallee::Fn => String::from("this `fn`"),
                    EffectCallee::Reference => String::from("a reference to its implementation"),
                };
                let effect = program.name(effect);
                let message = match user {
                    EffectUser::Function(user) => format!(
                        "`{}` does not declare `{effect}`, which {callee} uses",
                        program.item_name(user)
                    ),
                    EffectUser::Comptime => format!(
                        "{callee} uses `{effect}`, and what is computed as the program is \
                         compiled has no effects"
                    ),
                };
                (message, at)
            }
            Self::EntryEffect { entry, effect, at } => (
                format!(
                    "{entry} uses `{0}`, and no impl of `{0}` is marked `@default`, which the \
                     program would start with",
                    program.name(effect)
                ),
                at,
            ),
            Self::EntryDyn { entry, effect, at } => (
                format!(
                    "{entry} starts with one implementation of `{0}`, and uses it as \
                     `impl {0}`",
                    program.name(effect)
                ),
                at,
            ),
            Self::OperationReached { effect, held, at } => {
                let effect = program.name(effect);
                let what = match held {
                    EffectHeld::Used => format!("what is passed here uses `{effect}`"),
                    EffectHeld::Unknown(name) => format!(
                        "what `{}` holds may be a closure that uses `{effect}`",
                        symbol(name)
                    ),
                    EffectHeld::Param => {
                        format!("a value of a type parameter may be a closure that uses `{effect}`")
                    }
                };
                (
                    format!(
                        "{what}, and an operation of `{effect}` changes its implementation as \
                         it runs"
                    ),
                    at,
                )
            }
            Self::ImplementationReaches { effect, held, at } => {
                let effect = program.name(effect);
                let what = match held {
                    EffectHeld::Used => String::from("this holds what uses an effect"),
                    EffectHeld::Unknown(name) => {
                        format!("what `{}` holds may use an effect", symbol(name))
                    }
                    EffectHeld::Param => {
                        String::from("a value of a type parameter may use an effect")
                    }
                };
                (
                    format!("{what}, and an implementation of `{effect}` uses none"),
                    at,
                )
            }
            Self::ExecutableOfNothing { at } => (
                String::from(
                    "this names the executable of a program, and the package has no `fn main`",
                ),
                at,
            ),
            Self::GenericMain { at } => (String::from("`main` takes no generic parameters"), at),
            Self::InstanceTooDeep { instance } => {
                program.note_callers(instance, &mut notes);
                let caller = program.callers.get(&instance);
                let at = caller.expect("an instance too deep is called").at;
                let message = format!(
                    "this call makes an instance of `{}` deeper than the {} instances a program \
                     may make inside one another",
                    program.item_name(program.instances[instance].def),
                    Program::INSTANCE_DEPTH_MAX,
                );
                (message, at)
            }
            Self::InstanceTooLarge { def, caller, at } => {
                program.note_callers(caller, &mut notes);
                let message = format!(
                    "this call makes an instance of `{}` whose arguments are written with more \
                     than {NODES_MAX} types",
                    program.item_name(def),
                );
                (message, at)
            }
            Self::TooManyInstances { at, max } => (
                format!(
                    "this call makes an instance of a generic function past the {max} a program \
                     may have",
                ),
                at,
            ),
            Self::MustCloseArg {
                ty,
                of: ArgOf::Param { def, name },
                at,
            } => (
                format!(
                    "{} is must-close, and `{}` of `{}` takes no must-close type: a parameter \
                     marked `@must_close` does",
                    program.ty_phrase(ty),
                    symbol(name),
                    program.item_name(def),
                ),
                at,
            ),
            Self::MustCloseArg {
                ty,
                of: ArgOf::Element,
                at,
            } => (
                format!(
                    "{} is must-close, and an array holds no must-close values: no pattern \
                     takes one apart",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::UnsizedArg {
                ty,
                of: ArgOf::Param { def, name },
                at,
            } => (
                format!(
                    "{} has no size of its own, and `{}` of `{}` takes no such type: a \
                     parameter marked `@unsized` does",
                    program.ty_phrase(ty),
                    symbol(name),
                    program.item_name(def),
                ),
                at,
            ),
            Self::UnsizedArg {
                ty,
                of: ArgOf::Element,
                at,
            } => (
                format!(
                    "{} has no size of its own, and an array's values each have one: it holds \
                     references to such values",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::UnsizedValue { ty, at } => (
                format!(
                    "{} has no size of its own, so it is held behind a reference or a pointer",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::ArrayArgs { found, at } => (
                format!(
                    "`Array` takes the type of its values and their number, as `Array[u8, 64]`, \
                     and {found} {} written",
                    if found == 1 { "is" } else { "are" }
                ),
                at,
            ),
            Self::NotGeneric { at } => (String::from("this takes no generic arguments"), at),
            Self::GenericArgCount { def, found, at } => {
                // A trait's `Self`, and an effect's, is no argument written.
                let first = u32::from(matches!(
                    program.defs[def].kind,
                    DefKind::Trait | DefKind::Effect
                ));
                let params =
                    &program.generic_params[index::to_usize(program.generics[def].start + first)
                        ..index::to_usize(
                            program.generics[def].start + program.written_generic_count(def),
                        )];
                let most = params.len();
                let least = params
                    .iter()
                    .take_while(|param| {
                        !matches!(
                            param.kind,
                            GenericKind::Ty {
                                default: Some(_),
                                ..
                            }
                        )
                    })
                    .count();
                let takes = match (least, most) {
                    (1, 1) => String::from("1 generic argument"),
                    (least, most) if least == most => format!("{most} generic arguments"),
                    (least, most) => format!("{least} to {most} generic arguments"),
                };
                let written = match found {
                    1 => String::from("1 is written"),
                    found => format!("{found} are written"),
                };
                let name = program.item_name(def);
                (format!("`{name}` takes {takes}, and {written}"), at)
            }
            Self::ValueArg { ty, at } => (
                format!(
                    "expected a `{}`: an integer literal, a value parameter of the type, or a \
                     comptime value of it",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::NotComptime { at } => (
                format!(
                    "`{}` is no comptime value: it is known only as the program runs",
                    text(at)
                ),
                at,
            ),
            Self::ComptimeCycle { def, at } => {
                notes = note("declared here", program.def_location(def));
                let message = format!("{} needs its own value", comptime(def));
                (message, at)
            }
            Self::ComptimeTooDeep { max, at } => (
                format!("more than {max} comptime values wait on this one"),
                at,
            ),
            Self::ComptimePanicked {
                def,
                what,
                panicked,
            } => {
                notes = note("panicked here", panicked);
                let message = format!("computing {} panicked: {}", comptime(def), symbol(what));
                (message, program.def_location(def))
            }
            Self::ComptimeUndefined { def, what, inside } => {
                notes = note("here", inside);
                let message = format!("computing {}: {what}", comptime(def));
                (message, program.def_location(def))
            }
            Self::ComptimeSyscall { def } => (
                format!(
                    "computing {} asks the system, which runs only in the program",
                    comptime(def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeExtern { def, callee } => {
                notes = note("declared here", program.def_location(callee));
                let message = format!(
                    "computing {} calls `{}`, an `extern fn`, which runs only in the program",
                    comptime(def),
                    program.item_name(callee)
                );
                (message, program.def_location(def))
            }
            Self::ComptimeHeld { def } => (
                format!(
                    "{} holds memory of the heap, which ends with its computing: `Box.leak` \
                     gives what lives on",
                    comptime(def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeMoved { def, ty } => (
                format!(
                    "{} refers to {} that comptime code made, which is no data of the program, as it \
                     is not `Copy`",
                    comptime(def),
                    program.ty_phrase(ty)
                ),
                program.def_location(def),
            ),
            Self::ComptimeFnShape { at } => (
                String::from(
                    "the function of a `comptime` value is `fn(heap: Heap) -> T { }`, with nothing else",
                ),
                at,
            ),
            Self::ComptimeOutOfFuel { def, fuel } => (
                format!("computing {} takes more than {fuel} steps", comptime(def)),
                program.def_location(def),
            ),
            Self::ComptimeTooDeepCalls { def, at } => {
                notes = note("called here", at);
                let message = format!(
                    "computing {} makes more than {} calls inside one another, or more than \
                     {} MiB of their locals",
                    comptime(def),
                    Program::COMPTIME_CALLS_MAX,
                    Machine::STACK_BYTES_MAX / (1024 * 1024)
                );
                (message, program.def_location(def))
            }
            Self::DefaultCycle { at } => (String::from("this default needs itself"), at),
            Self::TypeNameCycle { def, at } => (
                format!("the type `{}` names needs itself", program.name(def)),
                at,
            ),
            Self::TypeNameInBody { at } => (
                String::from("a name for a type is declared in a module, outside its functions"),
                at,
            ),
            Self::DefaultRefused { at } => (
                String::from(
                    "only a struct's or an enum's type parameter takes a default: a function's \
                     argument left out is inferred",
                ),
                at,
            ),
            Self::DefaultNotLast { at, default } => {
                notes = note("a default is given here", default);
                (
                    String::from("a parameter after one with a default has one too"),
                    at,
                )
            }
            Self::ValueParamType { at } => {
                (String::from("a value parameter is of an integer type"), at)
            }
            Self::CannotInfer { name, at } => (
                format!(
                    "nothing here states the argument of `{}`: write it in `[]`",
                    symbol(name)
                ),
                at,
            ),
            Self::TypeTooLarge { at } => (
                format!("the type of this is written with more than {NODES_MAX} types"),
                at,
            ),
            Self::TypeNotKnown { at } => (
                String::from(
                    "nothing before this states its type: write it where the value is made",
                ),
                at,
            ),
            Self::JumpFromDefer { at } => {
                (format!("`{}` cannot leave a deferred call", text(at)), at)
            }
        };
        Diagnostic {
            severity: Severity::Error,
            message,
            place: Place::Span(location),
            notes,
        }
    }
}

/// What keeps something from where it is named, that `seen` sees.
fn private_to(program: &Program, seen: Audience) -> String {
    match seen {
        Audience::Module => String::from("is private to its module"),
        Audience::Under(path) => {
            let names: Vec<_> = program.paths[path]
                .iter()
                .map(|&name| &program.symbols[name])
                .collect();
            format!(
                "is private to `{}` and the modules under it",
                names.join(".")
            )
        }
        Audience::Package => String::from("is private to its package"),
        Audience::Everyone => unreachable!("every module sees what is `export`"),
    }
}
