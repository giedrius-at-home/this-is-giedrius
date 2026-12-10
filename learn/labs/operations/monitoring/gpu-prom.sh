#!/bin/sh
# Write the GPU's readings for node_exporter's textfile collector, every
# 5 s, for SECONDS seconds (at most 600), into DIR/gpu.prom.
#
#     sh gpu-prom.sh DIR SECONDS
#
# One line of nvidia-smi per GPU becomes five gauges labelled by the
# GPU's index. The file is written under another name and renamed, so
# node_exporter never reads half a file. A loop under your control stands
# in here for the systemd timer a real node would use.
DIR=${1:?usage: sh gpu-prom.sh DIR SECONDS}
SECONDS_MAX=${2:?usage: sh gpu-prom.sh DIR SECONDS}
[ "$SECONDS_MAX" -le 600 ] || { echo "at most 600 s" >&2; exit 2; }
end=$(( $(date +%s) + SECONDS_MAX ))
while [ "$(date +%s)" -lt "$end" ]; do
  nvidia-smi --query-gpu=index,temperature.gpu,clocks.sm,clocks.max.sm,power.draw,utilization.gpu \
      --format=csv,noheader,nounits | awk -F', ' '
    BEGIN {
      print "# HELP lab_gpu_temperature_celsius GPU temperature, from nvidia-smi."
      print "# TYPE lab_gpu_temperature_celsius gauge"
      print "# HELP lab_gpu_sm_clock_hertz SM clock now, from nvidia-smi."
      print "# TYPE lab_gpu_sm_clock_hertz gauge"
      print "# HELP lab_gpu_sm_clock_max_hertz Highest SM clock, from nvidia-smi."
      print "# TYPE lab_gpu_sm_clock_max_hertz gauge"
      print "# HELP lab_gpu_power_watts Board power, from nvidia-smi."
      print "# TYPE lab_gpu_power_watts gauge"
      print "# HELP lab_gpu_utilization_ratio Share of the last sample period a kernel ran."
      print "# TYPE lab_gpu_utilization_ratio gauge"
    }
    {
      g = "{gpu=\"" $1 "\"}"
      print "lab_gpu_temperature_celsius" g, $2
      printf "lab_gpu_sm_clock_hertz%s %.0f\n", g, $3 * 1000000
      printf "lab_gpu_sm_clock_max_hertz%s %.0f\n", g, $4 * 1000000
      if ($5 != "[N/A]") print "lab_gpu_power_watts" g, $5
      print "lab_gpu_utilization_ratio" g, $6 / 100
    }' > "$DIR/gpu.prom.tmp" && mv "$DIR/gpu.prom.tmp" "$DIR/gpu.prom"
  sleep 5
done
