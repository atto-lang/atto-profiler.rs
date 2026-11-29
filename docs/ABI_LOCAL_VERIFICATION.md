# ABI portability checks, 2026-11-29

Exact C source blob 9b8d0d5c4ab8446d10b2cd2ec17a3587ae243a8c reconstructed and verified by git hash-object. Four local executable checks passed: GCC and Clang at -O1 and -O2, all with -std=c11 -Wall -Wextra -Werror -fsanitize=undefined. Each exercises the 64-byte vector and five unsigned endian boundaries.

Independent Java source blob 36b67ce45061b1085a666de0b42459db4172e322 tested with javac 21.0.12.1 -Xlint:all -Werror; normal JVM and -Xint runs passed the same vector, five unsigned bit patterns, and wrong-endian negative control. Java signed longs carry the exact unsigned bit patterns; semantic conversion to unsigned counters remains adapter responsibility.

These are independent host ABI checks, not actual Atto JVM/LLVM/Rust guest producer tests, compiler parity, or full exact-head CI. The Rust tests and compiler-generated guest execution still require an authorized runner. The CI job now includes both host vector implementations.
