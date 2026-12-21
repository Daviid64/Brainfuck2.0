#!/bin/bash
cargo build --release && cp target/release/bfc . && ./tests.sh
