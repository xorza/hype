# Open issues

- **A function's name is refused where a closure that calls it is taken.** Of `struct Item { name: &Str }` and `fn name_of(item: &Item) -> &Str { item.name }`, `items.first().map(name_of)` is refused, as "what a
  `fn` gives for a type parameter holds none of its own arguments", and `items.first().map(|item| name_of(item))` is not.

- **Of some wrong programs the two compilers tell other errors, or word one differently.** Of 13,100 random changes of the cases that both take, they tell a different list of 106, and refuse the same ones. Seen: where a type inside an
  `Option` is given up on, one tells what stands in its place and the other does not; an associated value named after what has none, in a header or a length, as `Array[4, true.WIDE]`; an effect
  held by a closure whose parameter nothing states; a value of an `unsafe fn` given for a number.

- **`library/window/tests/window.py` fails by the proprietary driver of an NVIDIA GPU on Linux**, and passes by Mesa's software driver, as in CI. In the first picture that is read, 800 by 600 as a dma-buf, the rows from 513 on have
  black runs of 192 to 640 pixels, and those above are whole. A wait of 0.1 s before the picture is read changes nothing, so it is not that the GPU has yet to write it. The cause is not known.
