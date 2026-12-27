#import bevy_ui::ui_vertex_output::UiVertexOutput

@group(1) @binding(0) var<uniform> card: vec4<f32>;
@group(1) @binding(1) var<uniform> hangar: vec4<f32>;
@group(1) @binding(2) var<uniform> clock: vec4<f32>;
@group(1) @binding(3) var page: texture_2d<f32>;
@group(1) @binding(4) var page_sampler: sampler;
@group(1) @binding(5) var back: texture_2d<f32>;
@group(1) @binding(6) var back_sampler: sampler;

const PAPER = vec3<f32>(1., 0.818, 0.475);
const DARK = vec3<f32>(0.0025, 0.014, 0.022);
const RED = vec3<f32>(0.79, 0.034, 0.008);
const PI = 3.14159265;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p.xyx * vec3<f32>(0.1031, 0.103, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// Fixed fibers and larger changes of direction in the grain. The same paper
// coordinates travel with the print, so it doesn't boil when the sheet turns.
fn noise(x: f32) -> f32 {
    let i = floor(x);
    return mix(hash(vec2<f32>(i, 4.)), hash(vec2<f32>(i+1., 4.)), fract(x)) - 0.5;
}
fn rip(x: f32) -> f32 {
    return noise(x * 13.) * 0.031 + noise(x * 48.) * 0.016 +
           noise(x * 152.) * 0.009 + noise(x * 341.) * 0.008;
}
fn turn(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(c*p.x-s*p.y, s*p.x+c*p.y);
}
fn photograph(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(page, page_sampler, uv, 0.).rgb;
}
fn over(back: vec4<f32>, col: vec3<f32>, a: f32) -> vec4<f32> {
    let rest = back.a * (1.-a);
    return vec4<f32>((back.rgb * rest + col * a) / max(0.0001, rest+a), rest+a);
}

// A reversible slate in the briefing room. Intersect the same solid frame
// from either side, including the narrow wooden edge when it is horizontal.
fn board(uv: vec2<f32>, pixels: vec2<f32>, t: f32) -> vec4<f32> {
    let aspect = pixels.x / pixels.y;
    let panel = vec2<f32>(aspect, 1.);
    let p = (uv - 0.5)*panel;
    let extent = panel * 0.5;
    let out = 1.-pow(1.-saturate(t/0.255),2.);
    let push = saturate((t-0.715)/0.285);
    let scale = 1.-0.315*out*(1.-push*push);
    let swing = smoothstep(0.21,0.79,t);
    let a = PI*clock.z*swing;
    let cs = cos(a);
    let sn = sin(a);
    let f = 1.58;
    let depth = 0.018;
    let z = f/scale + depth;
    let grain = hash(floor(uv*pixels));
    // Window light, timber wall seams and a pair of fixed pivot brackets.
    let wall = p/scale;
    let light = wall.x + 0.47*wall.y + 0.26;
    let sun = smoothstep(-1.2,-0.22,light)*(1.-smoothstep(0.22,0.94,light));
    let stripe = smoothstep(0.01,0.14,abs(fract(3.2*light)-0.5));
    let seam = smoothstep(0.,0.012,abs(fract(wall.x*3.2)-0.5));
    let vignette = saturate(1.-dot(uv-0.5,uv-0.5)*1.58);
    var col = (DARK*1.4 + vec3<f32>(0.017,0.063,0.059)*sun*(0.53+0.47*stripe))
            * (0.68+0.45*grain)*vignette*(0.72+0.28*seam);
    let iron = vec3<f32>(0.051,0.074,0.073);
    let brass = vec3<f32>(0.66,0.395,0.128);
    let axis = vec2<f32>(abs(wall.x) - extent.x - 0.094, wall.y);
    if abs(axis.x) < 0.024 && axis.y > 0. {
        col = iron*(0.3+smoothstep(-0.019,0.018,axis.x)*0.8+0.22*grain);
        if abs(axis.x+0.019) < 0.002 { col = brass*0.58; }
    }
    if axis.x > -0.14 && axis.x < 0. && abs(axis.y) < 0.014 {
        col = brass*(0.31+0.45*cos((axis.y+0.005)*118.));
    }
    let r = length(axis);
    if r < 0.043 {
        col = iron*(1.0 + 0.37*grain - axis.y*12.);
        if abs(r-0.037)<0.002 || r<0.021 { col = brass*(0.7-10.*axis.y); }
        if r < 0.011 {col = iron;}
    }
    // Rotate the eye ray into board coordinates, then intersect the box.
    let eye = vec3<f32>(0.,-sn*z,-cs*z);
    let ray = vec3<f32>(p.x,cs*p.y+sn*f,-sn*p.y+cs*f);
    let half_size = vec3<f32>(extent+0.041, depth);
    let inv = 1./select(ray, vec3<f32>(0.000001),abs(ray)<vec3<f32>(0.000001));
    let near = min((-half_size-eye)*inv, (half_size-eye)*inv);
    let far = max((-half_size-eye)*inv, (half_size-eye)*inv);
    let dist = max(max(near.x,near.y),near.z);
    if dist > min(min(far.x,far.y),far.z) {
        return vec4<f32>(col,1.);
    }
    let hit = eye + dist*ray;
    let edge = abs(hit.xy)-extent;
    let lip = max(edge.x,edge.y);
    let side = near.z < dist;
    let shine = saturate(0.60+0.40*abs(cs)-0.20*sn);
    let across = select(hit.x, hit.y, edge.x>edge.y);
    if side || lip >= 0.012 {
        let d = select(lip, hit.z, side);
        let wood = noise(710.*d+sin(across*19.)*0.7)+0.44*noise(114.*d+across);
        col = vec3<f32>(0.283,0.121,0.045)*(0.82+0.39*wood+0.24*grain);
        if side {
            col *= (0.58 + 0.19*sn);
            if abs(hit.z)>0.014 {col *= 1.72;}
        } else {
            if lip < 0.016 || lip > 0.038 {col *= 0.32;}
            if abs(lip-0.019)<0.0019 || abs(lip-0.035)<0.001 {col=brass;}
            // Brass corner straps, steel pivot straps and recessed bolts.
            let corner = min(edge.x,edge.y)>-0.057;
            let pin = edge.x>0. && abs(hit.y)<0.055;
            if pin || corner {
                col = select(brass,iron,pin)*(0.58+0.45*grain);
                let screw = length(vec2<f32>(lip-0.026,select(min(edge.x,edge.y)+0.033,abs(hit.y)-0.032,pin)));
                if screw<0.0075 {col=iron*0.24;}
                if screw<0.005 {col=brass*(0.45+grain);}
            }
        }
        return vec4<f32>(col*shine,1.);
    }
    let slate = vec3<f32>(0.008,0.045,0.042)*(0.64+0.49*grain);
    if lip >= 0. {
        return vec4<f32>(select(slate, PAPER*0.5,abs(lip-0.005)<0.0011)*shine,1.);
    }
    let coord = 0.5+vec2<f32>(hit.x,select(hit.y,-hit.y,hit.z>0.))/panel;
    var print = photograph(coord);
    if hit.z>0. { print = textureSampleLevel(back, back_sampler, coord, 0.).rgb; }
    let rim = 1.-smoothstep(-0.012,0.,lip);
    let chalk = (1.-abs(cs))*0.42 + (1.-scale)*0.23;
    return vec4<f32>(mix(print, slate, chalk)*shine*mix(1.,0.48*rim+0.52,out*(1.-push)),1.);
}

fn battle(uv: vec2<f32>, t: f32) -> vec4<f32> {
    // No crossfade between map and world. Both cuts have a fully black hold.
    if t >= 0.44 {
        return vec4<f32>(0.,0.,0.,1.-smoothstep(0.59,1.,t));
    }
    let fade = smoothstep(0.09,0.44,t);
    if clock.y == 6. { return vec4<f32>(0.,0.,0.,fade); }
    let k = t/0.44;
    let zoom = 1.-1./(1.+5.8*k*k);
    let focus = mix(vec2<f32>(0.5),card.xy,zoom);
    let span = (uv-0.5)*(1.-zoom);
    var ink = vec3<f32>(0.);
    for (var i = 0; i<7; i++) {
        ink += photograph(focus+span*(1.+0.022*k*(f32(i)-3.)));
    }
    return vec4<f32>(ink/7.*(1.-fade)*(1.-fade),1.);
}

// Sheet changes use a single traveling edge. Sample the old page only on
// the dry side so the two sets of text never blend together.
fn page_turn(uv: vec2<f32>, pixels: vec2<f32>, t: f32) -> vec4<f32> {
    let panel = clock.y == 2.;
    let leaf = clock.y == 3.;
    let reveal = clock.y == 4.;
    let reverse = clock.z < 0.;
    let keep_nav = panel || leaf;
    if keep_nav && uv.y < 0.10 && (leaf || uv.x > 0.44) {
        return vec4<f32>(0.);
    }

    let p = select(uv, uv.yx, panel);
    let axis = select(p.x, 1.-p.x, reverse);
    let scale = select(1., 0.63, keep_nav);
    let ease = t * (1. + (1.-t)*(0.8*t-0.12));
    let slope = select(0.148, -0.054, panel) * scale;
    let path = axis + (p.y-0.5)*slope;
    let edge = mix(-0.16, 1.20, ease);
    let gap = edge-path;
    if gap > 0.18 { return vec4<f32>(0.); }
    var base = DARK;
    if !reveal { base = photograph(uv); }
    if gap < -0.11 { return vec4<f32>(base,1.); }

    // Smaller overlays keep their sliding paper edge.
    let across = p.y + 0.022*p.x;
    let grain = hash(floor(uv*pixels));
    let h = gap - 0.26*rip(across) + 0.0015*(grain-0.5);
    if h < 0. { return vec4<f32>(mix(base, DARK, 0.56*exp(38.*h)), 1.); }
    let fold = h / (0.013+noise(across*42.)*0.004);
    let paper = PAPER*(0.68+0.23*sin(fold*PI)+0.16*grain);
    let color = mix(paper, DARK, smoothstep(0.55,0.69,fold));
    let edge_alpha = 1.-smoothstep(0.95,1.1,fold);
    return vec4<f32>(mix(DARK,color,edge_alpha),max(edge_alpha,0.5*exp(-44.*h)));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let t = clock.x;
    if t < 0. { discard; }
    // A resize during capture can invalidate the source frame. An uncopied
    // GPU image is transparent; leave the current page fully usable.
    if clock.y == 6. { return battle(in.uv,t); }
    if clock.y != 4. && textureLoad(page, vec2<i32>(1,1), 0).a < 0.001 { discard; }
    if clock.y == 1. {
        if t == 0. { return vec4<f32>(photograph(in.uv),1.); }
        if t >= 1. || textureLoad(back, vec2<i32>(1,1), 0).a < 0.001 { discard; }
        return board(in.uv,in.size,t);
    }
    if clock.y == 5. { return battle(in.uv,t); }
    if clock.y > 0. { return page_turn(in.uv, in.size, t); }
    let uv = in.uv;
    let px = in.size;
    let peel = smoothstep(0., 0.49, t);
    let f = saturate((t-0.49)/0.411);
    let fly = f*f*(1.8-0.8*f);
    let land = smoothstep(0.855, 0.902, t) * (1.-smoothstep(0.905, 1.08, t));
    let curl = sin(peel*PI);
    let flutter = sin(f*PI);
    let original = (uv-card.xy)/card.zw + 0.5;
    let cut = 1.1 - 1.22*peel;
    let fade = 1.-smoothstep(0.355, 0.55, t);
    var out = vec4<f32>(DARK, 0.24 * (1.-smoothstep(0.54, 0.855, t)));
    if fade > 0. {
        let inside = all(original >= vec2<f32>(0.)) && all(original <= vec2<f32>(1.));
        let old = photograph(uv) * (1.-smoothstep(0., 0.23, t)*0.48 - smoothstep(0.29,0.45,t)*0.48);
        out = over(out, select(old, DARK, inside), fade);
    }

    // Three split nib marks ring the destination without covering its text.
    let b = (uv-hangar.xy) / hangar.zw;
    let skew = vec2<f32>(b.x + b.y*0.066, b.y);
    let distance = max(abs(skew.x), abs(skew.y));
    if land > 0. && distance < 1.35 {
        let fleck = hash(floor(uv*px));
        let band = abs(distance-0.515);
        let line = 1.-smoothstep(0.02, 0.061, band);
        let halo = exp(-8.*band);
        out = over(out, mix(RED, PAPER, line), land*(0.33*halo+0.64*line));
        let radial = turn(uv*px-hangar.xy*px, 0.16);
        let ray = abs(atan2(radial.y, radial.x))*9.;
        let sparkle = pow(max(cos(ray),0.), 20.);
        let fringe = smoothstep(0.55,0.62,distance) * (1.-smoothstep(0.69, 1.26, distance));
        out = over(out, PAPER, land * sparkle * fringe * (0.5+0.5*fleck));
    }
    if f >= 1. { return out; }

    let sign_x = select(-1., 1., card.x > hangar.x);
    let center = mix(card.xy,hangar.xy,fly) + vec2<f32>(0.045*sign_x,-0.03)*flutter;
    let scale = 1.-0.96*fly;
    let angle = sign_x * (0.055*peel*peel*peel*(1.-fly) + 0.34*flutter);
    let size = card.zw*px*scale;
    var local = turn((uv-center)*px,-angle)/size+0.5;
    let lift = 0.23*peel*(1.-fly) + 0.055*flutter;
    let wave = (0.026*curl + 0.042*flutter)*sin(local.x*5.6 - f*7.);
    let ridge = cut + (local.x - 0.5)*0.15*curl + wave;
    let bent = smoothstep(ridge-0.05,ridge+0.11,local.y);
    // A continuous fold. The glued part stays put and only the loose end
    // foreshortens and drifts, until the last corner leaves the backing.
    let along = max(0., local.y-ridge);
    local.y += along * lift / (1.-lift) + wave*bent;
    local.x = (local.x-0.5)/(1.+bent*(0.05*curl-0.13*flutter)) + 0.5
              - along*0.034*peel*(1.-fly);
    let fray = smoothstep(0.,0.14,t);
    let edges = min(local,1.-local);
    let coarse = min(edges.x, edges.y);
    if coarse > -0.13 {
        let lip = rip(local.x+3.7);
        let seam = local.y - ridge - lip * curl;
        let side = rip(local.y + select(6.,9.,local.x > 0.5));
        let edge = min(edges.x - fray*(side+0.004)*bent,edges.y - fray*(lip+0.004)*bent);
        let grain = hash(floor(local * card.zw * px));
        let back = PAPER * (0.89 + 0.14*grain);
        if edge > 0. {
            let photo = photograph(card.xy+(clamp(local,vec2<f32>(0.001),vec2<f32>(0.999))-0.5)*card.zw);
            let roll = seam / max(0.012, 0.114*curl);
            let shade = 1.-0.53*exp(-abs(roll+0.19)*3.8)*curl;
            let fold = smoothstep(-0.10, 0., roll) * (1.-smoothstep(0.62, 0.78, roll));
            let reverse = back*(0.64+0.38*cos((roll-0.18)*3.95)) + photo*0.08;
            var paper = mix(photo*shade, reverse, fold*smoothstep(0.,0.19,curl));
            let fibers = 1.-smoothstep(0.001,0.009+0.011*grain,abs(seam));
            paper += PAPER * (fibers*0.75+0.22*exp(-abs(roll-0.85)*5.))*curl;
            paper = mix(paper,back,(1.-smoothstep(0.,0.011,edge))*fray*bent);
            out = over(out, paper, 1.-smoothstep(0.92,1.,f));
        } else {
            let shade = 0.55*exp(edge*31.)*fray*(1.-f)*bent;
            out = over(out, DARK, shade);
        }
    }
    // Pulp fragments break off along the advancing fold and fall behind.
    if t < 0.72 && original.x > -0.18 && original.x < 1.18 {
        let x = original.x*21.;
        let seed = floor(x);
        let r = hash(vec2<f32>(seed,3.));
        let age = t - (0.07 + r*0.355);
        let dy = 1.1 - 1.22*smoothstep(0.,0.49,0.07+r*0.355) + age*(0.34+age*1.8);
        let q = vec2<f32>(fract(x)-0.5, (original.y-dy)*21.);
        let piece = abs(turn(q,r*8.+age*12.));
        let chip = (1.-smoothstep(0.12,0.18,piece.x))*(1.-smoothstep(0.026,0.07,piece.y));
        out = over(out, PAPER, chip * smoothstep(0.,0.035,age) * (1.-smoothstep(0.06,0.26,age)));
    }
    return out;
}
