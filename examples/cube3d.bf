// 3D 互動旋轉立方點陣（標準 BlockForge 語法進行 3D 透視投影）
// 方向鍵可加速旋轉

global rx = 25
global ry = 0

sprite Camera3D {
    when start {
        set_background(14, 18, 28)
        hide()
    }

    when tick {
        ry += 48 * dt()
        rx += 22 * dt()
        if key_down("left")  { ry -= 120 * dt() }
        if key_down("right") { ry += 120 * dt() }
        if key_down("up")    { rx -= 120 * dt() }
        if key_down("down")  { rx += 120 * dt() }
    }
}

sprite Voxel {
    var px = 0
    var py = 0
    var pz = 0

    when start {
        hide()
        var ix = -1
        repeat 3 {
            var iy = -1
            repeat 3 {
                var iz = -1
                repeat 3 {
                    px = ix * 85
                    py = iy * 85
                    pz = iz * 85
                    clone()
                    iz += 1
                }
                iy += 1
            }
            ix += 1
        }
    }

    when cloned {
        show()
        set_shape("circle")
        forever {
            var x1 = px * cos(ry) - pz * sin(ry)
            var z1 = px * sin(ry) + pz * cos(ry)
            var y2 = py * cos(rx) - z1 * sin(rx)
            var z2 = py * sin(rx) + z1 * cos(rx)
            var depth = z2 + 380
            var sc = 420 / depth
            goto(x1 * sc, y2 * sc)
            var r = clamp(24 * sc, 6, 42)
            set_size(r, r)
            set_layer(floor(-z2))
            var shade = clamp((220 - z2) / 360, 0.25, 1)
            set_color(floor(80 + 160 * shade), floor(150 + 95 * shade), 255)
            set_alpha(clamp(shade + 0.15, 0.35, 1))
        }
    }
}
