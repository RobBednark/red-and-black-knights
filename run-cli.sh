#!/usr/bin/env bash
set -euvx

if false; then
    time cargo run --release --bin cli -- -t 10000
    imgcat output.png

    filename=default_100000.png
    time cargo run --release --bin cli -- -t 100000 -o $filename
    imgcat $filename
fi

if false; then
    filename=1,2__no_p__100000.png
    time cargo run --release --bin cli -- -t 100000 -m 1,2 -o $filename
    imgcat $filename

    filename=1,2,1,2__p__100000.png
    time cargo run --release --bin cli -- -t 100000 -p 2 -m 1,2 -m 1,2 -o $filename
    imgcat $filename
fi

if true; then
    filename=5,2,7,99_100000.png
    time cargo run --release --bin cli -- -t 100000 -p 2 -m 5,2 -m 7,99 -o $filename
    imgcat $filename

    filename=0,8_5,2_7,99__500000.png
    time cargo run --release --bin cli -- -t 500000 -p 3 -m 0,8 -m 5,2 -m 7,99 -o $filename
    imgcat $filename
fi


exit

time cargo run --release --bin cli -- -p 1 -m 1,2
exit

time cargo run --release --bin cli -- -p 4 -m 1,2 -m 2,2 -m 1,3 -m 2,3
exit

time cargo run --release --bin cli -- -p 1 -m 1,2 -t 1000 -o 1,2_1,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 10000 -o 1,2_10,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 100000 -o 1,2_100,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 1000000 -o 1,2_1,000,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 10000000 -o 1,2_10,000,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 100000000 -o 1,2_100,000,000.png
cargo run --release --bin cli -- -p 1 -m 1,2 -t 1000000000 -o 1,2_1,000,000,000.png