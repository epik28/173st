# Torch support removal

`native.tsv` comes from `TorchSupportOracle` against the pinned Beta 1.7.3
client. The oracle places a torch through `ob.a(gs,fd,iz,x,y,z,side)`, removes
its support through the native world setter, invokes `vm.c(fd,x,y,z)`, then
settles the native light queue. It checks all five torch metadata attachments
with stone support and metadata 5 on a fence. Every captured torch is removed,
all seven sampled block-light values become zero, and one dropped entity is
inserted into the native world entity list.

The Rust integration intentionally handles only a torch with a previously
recognized support (including the captured floor-fence case) when that support
becomes air. Unknown replacement materials and unloaded torch/support cells
are retained until separately captured.
