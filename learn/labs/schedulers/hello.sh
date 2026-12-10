#!/bin/bash
# A job on all three nodes: one task on each, then one step on the first only.
#SBATCH --job-name=hello
#SBATCH --nodes=3
#SBATCH --ntasks-per-node=1
#SBATCH --mem=100M
#SBATCH --time=00:02:00
#SBATCH --output=hello-%j.out

echo "batch script on $(hostname), job $SLURM_JOB_ID, nodes $SLURM_JOB_NODELIST"
srun hostname
srun --nodes=1 --ntasks=1 bash -c 'echo "step $SLURM_STEP_ID on $(hostname), $SLURM_CPUS_ON_NODE CPUs"'
