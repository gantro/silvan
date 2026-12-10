# Benchmark workloads

Record the machine, graphics backend, scale factor, workload and cache state for each result. Set budgets after measuring the first renderer and application prototype.

| Workload | Measurements |
| --- | --- |
| 1,000 static nodes and 100 distinct SVG icons | Cold first paint, template instantiation, GPU upload and binary size |
| 10,000 visible glyphs at 0.5×–8× zoom | Cold and warm raster/Slug CPU and GPU time, memory and quality |
| Repeated text/style updates and resize | Effect, cascade, layout and paint timings |
| 100,000-item virtual list | Live node count, memory and scroll frame time |
| Dynamic canvas paths | Encoding time, covered pixels, draw calls and GPU frame time |
| Idle and multi-window | Idle submissions, resource sharing and CPU/GPU memory |
