#!/bin/bash
# Six array tasks, at most two running at once; each only sleeps.
#SBATCH --job-name=days
#SBATCH --array=1-6%2
#SBATCH --mem=50M
#SBATCH --time=00:01:00
#SBATCH --output=days-%A_%a.out

echo "task $SLURM_ARRAY_TASK_ID of array $SLURM_ARRAY_JOB_ID, job $SLURM_JOB_ID, on $(hostname)"
sleep 20
