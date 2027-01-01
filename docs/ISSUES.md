# Open issues

- **`hype` runs out of stack at a `gpu fn` that makes a `RayQuery`.** `let _query = RayQuery(private: ())` in one marked `@Compute`, in the module that declares the struct, ends the compiler with `panic: out of stack`, used or not. Another module cannot write it, as the field is private.
