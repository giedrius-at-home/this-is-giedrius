#!/bin/bash
# A job that asks for 50 MB and tries to hold 200 MiB.
#SBATCH --job-name=oom
#SBATCH --mem=50M
#SBATCH --time=00:02:00
#SBATCH --output=oom-%j.out

echo "on $(hostname)"
python3 -I hog.py 200
echo "hog.py ended with status $?"
