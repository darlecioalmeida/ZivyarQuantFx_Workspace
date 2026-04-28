#!/bin/sh
set -eu

unset CARGO_TARGET_DIR
exec cargo run --quiet "$@"