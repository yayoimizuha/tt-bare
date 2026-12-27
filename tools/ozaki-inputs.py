"""Generate the torus_ii validation set and G01 seed 42 inputs in an empty directory."""

import argparse
import sys
from pathlib import Path

import numpy as np


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("torus", type=Path, help="path to torus_ii (for validation/accuracy.py)")
    parser.add_argument("--large", action="store_true", help="also generate A and B (7.2 GB)")
    args = parser.parse_args()
    sys.path.insert(0, str(args.torus.resolve() / "validation"))
    from accuracy import cases

    with open("inputs", "xb") as data, open("names", "x") as names:
        for k in (1024, 19456, 32768):
            for name, a, bt in cases(k):
                assert a.shape == bt.shape == (16, k)
                print(k, name, file=names)
                for matrix in (a, bt.T):
                    matrix.astype("<f8", copy=False).tofile(data)
    if args.large:
        for side, path in enumerate(("A", "B")):
            with open(path, "xb") as data:
                x = np.empty((23040, 19456), dtype="<f8")
                for i in range(180):
                    rng = np.random.default_rng([42, side, i])
                    x[i * 128 : (i + 1) * 128] = rng.standard_normal((128, 19456))
                (x.T.copy() if side else x).tofile(data)
                del x


if __name__ == "__main__":
    main()
