# Scylla unit tests

Copied unchanged from `unit-tests/` of
[AeneasVerif/scylla](https://github.com/AeneasVerif/scylla) at commit
`416af8c6e3d237db3b93d446957537daf3841fde` (Apache-2.0, copyright the Scylla
authors). `function_pointers.c` is left out: Scylla's own Makefile lists it
under `BROKEN_UNIT_TESTS`.

They are the baseline of the corpus: `check-regular` must accept them and
the pipeline must leave their behaviour unchanged. Each defines `_main`,
which returns 0 on success.
