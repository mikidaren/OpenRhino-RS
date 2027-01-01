// Optional fixture reproduction only: npm exec with rhino3dm@8.17.0
// installed in an isolated directory, then node generate.cjs /path/to/rhino3dm.js.
// The product and Rust regression tests have no dependency on Node or this package.
const fs = require("fs"), path = require("path");
(async () => {
    const r = await require(path.resolve(process.argv[2]))();
    for (const strings of [false, true]) {
        const doc = new r.File3dm();
        const layer = new r.Layer();
        layer.name = "Independent archive layer";
        layer.color = { r: 30, g: 120, b: 210, a: 255 };
        if (strings) layer.setUserString("layer-key", "layer-value");
        const layerIndex = doc.layers().add(layer);
        const attrs = new r.ObjectAttributes();
        attrs.layerIndex = layerIndex;
        attrs.name = "Independent native line";
        if (strings) attrs.setUserString("attr-key", "attribute-value");
        const line = new r.LineCurve([1, 2, 3], [4, 5, 6]);
        line.domain = [0, 1];
        if (strings) line.setUserString("geometry-key", "geometry-value");
        doc.objects().add(line, attrs);
        const point = new r.ObjectAttributes();
        point.layerIndex = layerIndex;
        point.name = "Independent native point";
        doc.objects().addPoint([7, 8, 9], point);
        for (const v of [5, 6, 7, 8]) {
            const opt = new r.File3dmWriteOptions();
            opt.version = v;
            const bytes = doc.toByteArrayOptions(opt);
            const read = r.File3dm.fromByteArray(bytes);
            if (!read || read.archiveVersion !== v * 10 || read.objects().count !== 2)
                throw Error("Unexpected independent read for V" + v);
            fs.writeFileSync(path.join(__dirname, (strings ? "strings" : "reference") + "-v" + v + ".3dm"), bytes);
        }
    }
})().catch(e => { console.error(e); process.exit(1); });
