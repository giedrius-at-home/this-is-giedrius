# Before you open a laptop

Opening a laptop is optional and your decision; the lab is complete without
it. This list does not replace the maker's manual for your exact model: it
is what to have settled before you start. It is not a qualification.

## Before

- [ ] I have the maker's own service document for this exact model (for a
      ThinkPad, Lenovo's user guide or Hardware Maintenance Manual from
      download.lenovo.com; for another maker, what its support page offers
      for the model). No official guide for my model means I do not open it.
- [ ] I have read the warranty terms: what opening it does to them.
- [ ] I have written down, from `sudo dmidecode -t 17`, each memory
      device's `Locator` and `Bank Locator`, and from `lsblk` and
      `sudo nvme list` which drive is which.
- [ ] Data I care about is backed up elsewhere.
- [ ] Work surface: hard, clear, well lit; screws go in a tray in order.
- [ ] Static: I touch unpainted metal first and keep parts in their bags
      until they go in (*Working safely in a hall*).

## Power

- [ ] Shut down (not suspend, not hibernate). Lenovo's current guides ask
      for Fast Startup to be turned off first where Windows is installed.
- [ ] AC adapter and every cable unplugged. Lenovo: "Do not remove the base
      cover assembly when your computer is connected to ac power. Otherwise,
      there might be a risk of short circuits."
- [ ] The built-in battery disabled (Lenovo: in the firmware setup, Config,
      Power, which also turns the computer off) or disconnected, exactly as
      the manual for this model says, before anything else inside is
      touched.
- [ ] No interlock, sensor or seal defeated.

## Inside

- [ ] Memory slots found and matched to `Locator` / `Bank Locator`, or
      noted as soldered.
- [ ] The NVMe or SATA drive found and matched to its device.
- [ ] Fans and heat pipes looked at: dust noted, nothing forced.
- [ ] Nothing removed that the manual does not tell me to remove.

## After

- [ ] Every screw back where it came from; the base cover closed as the
      manual says.
- [ ] The battery reconnected or re-enabled the way the manual says.
- [ ] It boots; `sudo dmidecode -t 17`, `lsblk`, `sensors` and the SMART
      reading are as before.
