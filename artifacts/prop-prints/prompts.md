# 螺旋桨飞机立绘生成记录

内置 imagegen 生成了 43 张 PNG 图集。每幅画都有独立机型，按从左到右、从上到下的顺序排列。参考画和成品都在 `game/art` 目录下。

## 通用提示词

把 `{grid}`、`{nation}` 和 `{cells}` 分别替换为下方对应的布局、涂装和分镜。每张图集单独生成，背景不透明。

```text
Use case: stylized-concept
Asset type: a single full-bleed aircraft art atlas for a vintage flight game. Use the supplied sheet only as a painting-style reference. Create entirely NEW scenes with the specified aircraft. 
Layout: {grid}. Exact regular edge-to-edge grid, perfectly aligned hard cuts. NO borders, frames, dividers, margins, lettering, captions, labels, watermarks or type. Each individual panel is a separate wide 16:9 print. All equal sized. Exactly ONE airborne aircraft per panel, the hero LARGE and centered, wingtips and tail inside its own panel with ~5% breathing room, flying in a dynamic three-quarter banking view, alternate nose direction left/right. No aircraft crossing seams. 
Art direction: precisely match this richly detailed 1940s aviation poster lithograph. Fine dark ink contours around cowls, canopy glass, pilots, rivets and panel seams. Gouache highlights, bold sunlit shapes and deep warm shadows, weathered color on textured antique paper, subtle stipple. Sweeping translucent propeller arcs. Cream sculpted cumulus towers against deep petrol teal skies, beautiful specific miniature landscapes low below. Vary angles, skies and liveries, make each variant distinct. No 3D, no photo. {nation}
Aircraft for each position, strictly left to right, top to bottom. Do not print the names.
{cells}
```

## 布局

- **3 × 3**　wide landscape 16:9 canvas, exactly 3 COLUMNS x 3 ROWS = 9 paintings. Cut width into 3 equal parts and height into 3 equal parts
- **2 × 3**　landscape 32:27 canvas, exactly 2 COLUMNS x 3 ROWS = 6 paintings. Cut width into 2 equal parts and height into 3 equal parts
- **2 × 2**　wide landscape 16:9 canvas, exactly 2 COLUMNS x 2 ROWS = 4 paintings. Cut width into 2 equal parts and height into 2 equal parts

## 涂装

- **1**　Period American markings with white stars in navy roundels, bars for later aircraft.
- **2**　Period German black and white straight crosses, no swastikas. Vary splinter camouflage, spinners, bands and tactical colors.
- **3**　Illustrate peaceful restored museum aircraft in flight. Match the unmarked aircraft in the reference. NO military symbols or insignia of any kind anywhere on the aircraft, no emblems or crosses, absolutely blank unmarked tail fins. Distinguish the models by simple paint stripes, spinners and landscape. No violence or combat.
- **4**　Use British RAF red white blue roundels and fin flashes, change squadron accents.
- **5**　Use Japanese plain red sun disc national markings and yellow leading edges unless otherwise noted.
- **6**　Soviet red stars, distinctive spinner and band colors.

## 分镜和修订

### prop-usa-01.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: P-26A-34 M2 Peashooter blue body golden wings and wheel spats, open cockpit, wire braced MONOPLANE above California orchards. CENTER: P-26A-33 Peashooter silver cowling red chevron olive green and yellow, spatted wheels over grass airfield. RIGHT: P-26B-35 Peashooter blue yellow white band, spatted gear over a palm-lined harbor. 

Row 2 — LEFT: P-400 Airacobra long green pointed nose, shark mouth, jungle river valley. CENTER: P-38E Lightning silver grey twin-boom two props, greenhouse cockpit central pod, snow peaks. RIGHT: P-38G-1 Lightning olive drab twin booms TWO propellers yellow spinners, tropical island sea. 

Row 3 — LEFT: P-39Q-5 Airacobra olive with white tail, yellow spinner above pine lake. CENTER: P-63A-5 Kingcobra polished aluminium red spinner, ventral fin, above desert airfield. RIGHT: P-63A-10 Kingcobra dark olive drab white lightning streak, pointed spinner over cliffs.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 3-column 3-row atlas with identical aspect ratio (16:9), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. Correct the Bell Airacobra P-400 in MIDDLE LEFT and the three related mid-engine Bell fighters in the bottom row. Paint all four with their characteristic smooth, long clean pointed nose and NO exhaust stacks ahead of cockpit; instead move their exhaust stubs BEHIND the canopy on the sides of the fuselage midway between the cockpit and tail, and add the small dorsal airscoop just aft of canopy. On the MIDDLE LEFT P-400 remove the wide open chin radiator scoop that makes it look like a P-40, give it the same streamlined slim pointed nose shape as the P-39Q on bottom left, with a smaller red and white shark mouth painted onto it. Retain the existing paint and backgrounds. Leave P-26s and P-38s completely alone. All other panels and details are already correct, preserve exactly.

### prop-usa-02.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: P-63C-5 Kingcobra red tail, long green pointed nose, river valley. CENTER: P-38J-15 Lightning twin props and twin booms silver with blue tips, over arctic fjord. RIGHT: P-38L-5-LO Lightning twin props twin booms, black and white invasion stripes red spinners, over Normandy coast. 

Row 2 — LEFT: F-82E Twin Mustang TWO side-by-side connected black Mustang fuselages BOTH with cockpits and propellers; snowy pass. CENTER: P-36G Hawk radial engine green and white rudder, golden wheat. RIGHT: P-40F-10 Warhawk desert brown shark mouth above pyramids. 

Row 3 — LEFT: P-51 early Mustang framed razorback olive with white stripes, over Italy. CENTER: P-51D-5 Mustang bubble canopy silver red tail, above a fortified town. RIGHT: P-47D-22-RE Thunderbolt big radial razorback olive white bands, black and white checked nose, English farmhouses. One prop per aircraft except for the twin-engined P-38s and F-82. Three rows of three.

### prop-usa-03.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: P-47D-25 Thunderbolt burly silver radial bubble top yellow cowl black invasion stripes above Normandy. CENTER: P-47N-15 Thunderbolt broad squared wing tips, silver with blue checkers over Pacific. RIGHT: BF2C-1 Hawk US Navy silver open biplane yellow wings red cowl over airfield. 

Row 2 — LEFT: F3F-2 Grumman barrel-shaped biplane yellow wings green tail over ocean and ships. CENTER: F2A-1 Buffalo short chubby cowling yellow wings and red tail above islands. RIGHT: F4F-3 Wildcat light blue grey chunky early fighter above a distant aircraft carrier. 

Row 3 — LEFT: F4F-4 Wildcat folded-wing type in flight, white tail band above breakers. CENTER: F6F-5 Hellcat full dark navy blue white tail flash over palms. RIGHT: F4U-1A Corsair inverted gull wings three tone blue over jungle lagoon. Three rows of three. Only the third and fourth aircraft are biplanes.

### prop-usa-04.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: F4U-1A (USMC) Corsair US Marine inverted gull wing weathered blue above jungle airstrip. CENTER: F4U-1D Corsair cranked wings navy white arrow flash and paired drop tanks over carrier fleet. RIGHT: F8F-1 Bearcat compact dark blue bubble canopy with yellow nose over sunlit airfield. 

Row 2 — LEFT: F6F-5N Hellcat with black radar pod on starboard wing, moonlit clouds. CENTER: F4U-1C Corsair navy gull wings and cannon barrels over volcanic island. RIGHT: F7F-1 Tigercat TWO engines single tall tail dark blue banking across mountains. 

Row 3 — LEFT: OS2U-1 Kingfisher floatplane center float yellow wings silver body, battleship below. CENTER: OS2U-3 Kingfisher floatplane long pontoon blue gray, life raft below and ocean spray. RIGHT: SB2U-2 Vindicator long canopy pale grey yellow upper wings, tiny naval base below. Three rows of three. Only the Tigercat is a twin. The two Kingfisher floatplanes each need a big float.

### prop-usa-05.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: SB2U-3 Vindicator long green house canopy blue-grey early dive bomber over lagoon. CENTER: TBF-1C Avenger bulky long greenhouse, ball turret, navy tricolor over Pacific convoy. RIGHT: SBD-3 Dauntless radial with red perforated dive brakes diving above carrier. 

Row 2 — LEFT: A-36 Apache early Mustang single inline olive drab yellow bands, over Italian town. CENTER: A-20G-25 Havoc two radial engines short solid nose dark olive white stripe over railway. RIGHT: SB2C-1C Helldiver navy tricolor, rounded tail, above tropical atoll. 

Row 3 — LEFT: SB2C-4 Helldiver dark blue white arrow, dive brakes, diving through glowing clouds. CENTER: PBJ-1J US Marine Mitchell twin prop twin tail, glazed bombardier nose and dorsal turret in navy tricolor over sea. RIGHT: PBJ-1H USMC Mitchell twin prop twin fin short gun nose and cannon, dark blue over jungle islands. Three rows of three. Positions 5,8,9 are twin-engine aircraft, remaining planes have a single prop.

### prop-usa-06.png

参考图 `air-01.png`　布局 3 × 3　涂装 1

Row 1 — LEFT: P-61C-1 Black Widow black twin boom twin radial engines central cockpit pod, red trim over thunderhead. CENTER: A-26B-10 Invader two radial propellers dark olive solid nose, wing guns, railway. RIGHT: A-26B-50 Invader two radial propellers shiny silver red trim gun nose, over farm. 

Row 2 — LEFT: AD-2 Skyraider chunky SINGLE radial navy blue white tail flash with underwing stores above carrier. CENTER: AD-4 Skyraider single prop navy with light blue tips rockets over forest. RIGHT: AM-1 Mauler navy blue huge single prop and three torpedoes, coastal airfield. 

Row 3 — LEFT: TBD-1 Devastator long corrugated wings, long greenhouse canopy, single prop and torpedo, blue grey tropical dawn. CENTER: B-18A Bolo twin engines and glazed nose olive above desert canyon. RIGHT: PBY-5 Catalina Catalina flying boat two radial props on parasol wing, white hull grey back over surf. Three rows of three. Mind the engine counts.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 3-column 3-row atlas with identical aspect ratio (16:9), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. Edit only upper right panel. This A-26B-50 must have a solid polished metal nose with a few short gun stubs, like the dark green A-26 in the top middle. Replace the glazed navigator nose of the red and silver airplane by a smooth opaque silver metal nose, keeping the cockpit windscreen, silver body, red cowlings and both engines unchanged. Keep all other eight panels identical. All other panels and details are already correct, preserve exactly.

### prop-usa-07.png

参考图 `air-01.png`　布局 2 × 3　涂装 1

Row 1 — LEFT: PBY-5A Catalina amphibian flying boat, high parasol wing on central pylon, twin engines, midnight blue over moonlit islands. RIGHT: PBM-1 Mariner twin prop flying boat, gull wings, twin fins, blue upper white belly, harbor. 

Row 2 — LEFT: B-34 Ventura short twin engine twin fins, dark olive over mountains. RIGHT: B-25J-1 Mitchell twin engine twin fins glazed nose, olive drab white stripe, over rail bridge. 

Row 3 — LEFT: B-25J-20 Mitchell twin tail twin radial guns, silver red cowl rings in canyons. RIGHT: B-26B Marauder sleek cigar body with single high fin and two big radial engines, invasion stripes over French coast. Exactly two columns three rows. All are twin prop planes. No propeller on the central fuselage.

### prop-usa-08.png

参考图 `air-01.png`　布局 2 × 3　涂装 1

Row 1 — LEFT: B-17E Flying Fortress olive drab early waist gunner big single fin over green England. RIGHT: B-17E/L Flying Fortress olive with yellow tail white diagonal band above snow. 

Row 2 — LEFT: PB4Y-2 Privateer single tall tail long body white belly navy upper, Pacific coastline. RIGHT: B-17G-60-VE Flying Fortress polished silver red tail chin turret over Alpine castle. 

Row 3 — LEFT: B-24D-25-CO Liberator slab sided glazed nose twin oval fins sand colored over desert coast. RIGHT: B-29A-BN Superfortress long sleek silver glazed terraced nose, swept tall single tail over Fuji. Exactly two columns three rows. All are FOUR engine heavy bombers. Paint two engines per wing, no propeller on center fuselage. Wide enough to clearly show wings.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 2-column 3-row atlas with identical aspect ratio (32:27), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. In the TOP LEFT scene only, restore the missing outboard engine on the near wing of the olive Boeing B-17E. Add a complete matching radial engine nacelle and turning propeller on the foreground wing between the other nacelle and the white star. Copy the exact four-engine arrangement of the yellow-tail B-17 in the panel directly to its right. The B-17 in the upper left must have two engines on the left wing and two engines on the right wing for exactly 4 total, balanced on either side. Keep the green tail, olive paint and English fields. All six planes have four engines, two per wing. All other panels and details are already correct, preserve exactly.

### prop-ger-01.png

参考图 `air-04.png`　布局 3 × 3　涂装 2

Row 1 — LEFT: Bf 109 B-1 early slim two-bladed Jumo fighter, light dove grey, black spinner over olive groves. CENTER: Bf 109 C-1 early two-bladed prop, dark splinter green camouflage, red accent, over arched bridge. RIGHT: Bf 109 E-3 angular Emil square wingtips and yellow nose, above white chalk cliffs. 

Row 2 — LEFT: Bf 109 F-1 pointed Friedrich rounded wingtips grey green mottling white spinner, hayfields. CENTER: Bf 109 F-2 Friedrich yellow band and black spinner over snowy birches. RIGHT: Bf 109 F-4/trop tropical sand ochre with big green spots and white band, desert dunes. 

Row 3 — LEFT: Bf 109 G-2/trop Gustav sand and pale blue, black and white spiral spinner over turquoise Libyan harbor. CENTER: Bf 109 G-14 late bulged cowl grey with blue band, above fir trees and a mountain railway. RIGHT: Bf 109 G-10 sleek tall fin silver-grey and black green, red tail band over sunrise alpine peaks. All nine are different Messerschmitt 109 single prop inline-engined fighter variants. Nine unique scenes, three rows of three.

### prop-ger-02.png

参考图 `air-04.png`　布局 3 × 3　涂装 3

Row 1 — LEFT: He 51 A-1 open cockpit slender inline silver biplane with scarlet band over green farmland. CENTER: He 51 B-1 open cockpit silver biplane fixed wheels blue nose over a winding valley. RIGHT: He 51 C-1 open cockpit olive splinter biplane over sunbaked ruins. 

Row 2 — LEFT: He 51 C-1/L camouflaged biplane with small underwing bombs white stripe over olive groves. CENTER: He 112 V-5 Heinkel open cockpit inline monoplane silver with black cowling over grass field. RIGHT: He 112 A-0 Heinkel open cockpit monoplane, olive green chunky chin over old town. 

Row 3 — LEFT: C-3604 Swiss two seat attack aircraft long canopy TWIN tailfins ONE prop strong red white bands  in Alps. CENTER: Fw 190 A-1 stubby radial fighter grey yellow nose over coast. RIGHT: Fw 190 A-4 radial fighter black spinner green mottled, yellow tail over golden forest. Three rows of three. ONLY the first four are biplanes.

### prop-ger-03.png

参考图 `air-04.png`　布局 3 × 3　涂装 3

Row 1 — LEFT: Fw 190 A-5/U2 radial nose flame damper panel and belly tank, deep grey fighter, moonlit clouds. CENTER: Fw 190 A-5/U12 short radial grey yellow fighter with cannon pods over cliffs. RIGHT: Fw 190 A-8 radial armoured fighter black and white spiral, red fuselage band, over cobbled town. 

Row 2 — LEFT: Fw 190 D-12 long inline nose fighter spiral spinner green white striped tail above railway. CENTER: Ta 152 C-3 long squared nose short wings grey mottled high canopy over broken cloud. RIGHT: Do 17 Z-7 Flying Pencil twin prop and twin fin night fighter short black nose over harbor. 

Row 3 — LEFT: Do 217 J-1 large twin radial twin fin night fighter matt black over dusky city. CENTER: Do 217 J-2 twin radial twin fin fighter with nose radar antlers above searchlights. RIGHT: Ju 88 C-6 twin engine single fin fighter pale grey solid nose white spinner, above snow fields. First FIVE single prop Focke-Wulf fighters. Last FOUR twin engine night fighters with propellers only on wings.

### prop-ger-04.png

参考图 `air-04.png`　布局 3 × 3　涂装 3

Row 1 — LEFT: Do 217 N-1 Dornier pale shark grey twin fins long inline engines and nose radar over moonlit dock. CENTER: Do 217 N-2 Dornier nightfighter black belly twin tails nose radar, searchlight beams. RIGHT: Bf 110 C-7 Messerschmitt green splinter twin fin, two yellow spinners above channel cliffs. 

Row 2 — LEFT: Bf 110 F-2 Messerschmitt twin fin winter whitewash yellow band over birches. CENTER: Bf 110 G-2 Messerschmitt twin tails, ventral cannon pack olive mottled over clouds. RIGHT: Bf 110 G-4 Messerschmitt twin tails radar antlers on nose grey black on blue dusk. 

Row 3 — LEFT: Me 410 A-1/U2 Hornisse single tall fin pointed nose canopy, white spinners over rail yard. CENTER: Me 410 B-1/U2 Hornisse single fin grey and green, black spinners yellow band above mountains. RIGHT: Me 410 B-6/R3 Hornisse single fin with belly twin cannon pack and radar above ocean. All NINE are big twin-engine fighters with precisely two propellers, one on each wing, no propeller on nose. Three rows of three.

### prop-ger-05.png

参考图 `air-04.png`　布局 3 × 3　涂装 3

Row 1 — LEFT: Hs 123 A-1 Henschel radial open biplane with spatted fixed gear above pastures. CENTER: Ju 87 B-2 Stuka angular yellow nose inverted gull wing fixed spatted gear diving over port. RIGHT: Ju 87 R-2 Stuka desert ochre black nose fixed gear and wing tanks, coast. 

Row 2 — LEFT: Ju 87 G-1 Stuka long cannon pods under each wing, fixed gear green and yellow, above summer fields. CENTER: Ju 87 G-2 Stuka white winter camouflage extended wing with two long cannon pods fixed gear above birches. RIGHT: Hs 129 B-3 Henschel twin radial engines short angular armored cockpit massive single belly cannon above tank tracks. 

Row 3 — LEFT: Hs 129 B-2 Henschel twin radial nose cockpit desert camo in dunes. CENTER: Ju 87 D-3 Stuka pointed nose spatted wheels centerline bomb, olive splinter over railway. RIGHT: Ju 87 D-5 Stuka long gull wings gun barrels spatted wheels charcoal green winter valley. Ju 87s all have single inline engines, distinctive bent wings and fixed wheels. Only the Hs 129s have two propellers.

### prop-ger-06.png

参考图 `air-04.png`　布局 3 × 3　涂装 3

Row 1 — LEFT: Me 210 A-1 short fuselage Hornisse precursor grey and olive over coastal harbor. CENTER: Me 410 A-1/U4 Hornisse long central gun sticking out slim glazed tip grey white bands over Alps. RIGHT: Me 410 B-2/U4 Hornisse single long 50mm barrel under nose black spinners over clouds. 

Row 2 — LEFT: Me 410 A-1 Hornisse grey green yellow spinners above river valley. CENTER: Me 410 B-1 Hornisse grey red band banking high over rooftops. RIGHT: Do 335 A-1 Pfeil very long green angular single fuselage cruciform tail with FRONT and REAR inline propellers, over fields. 

Row 3 — LEFT: Do 335 A-0 Pfeil push-pull tractor front propeller and pusher tail propeller, single long body cruciform tail, grey over sunlit town. CENTER: Fw 190 F-8 stubby radial fighter green with belly bomb and yellow band above spruce trees. RIGHT: Do 17 E-1 Dornier flying pencil slim high wings twin tail fins glazed nose above stone aqueduct. The first five and last are twin engines on wings with a cockpit at the nose. The Do 335s have engine in nose and prop at the tail. Position 8 is a single-engined fighter.

### prop-ger-07.png

参考图 `air-04.png`　布局 2 × 3　涂装 2

Row 1 — LEFT: Do 17 Z-2 twin prop slender high wing twin tail glazed cockpit over Channel. RIGHT: He 115 C-1 twin radial bomber seaplane on two LONG FLOATS, over alpine lake. 

Row 2 — LEFT: BV 138 C-1 three engine flying boat short hull, HIGH wing, twin tail booms, top central third engine above Arctic pack ice. RIGHT: He 111 H-3 smooth twin engine with asymmetric fully glazed rounded nose and broad elliptical wings, above London docks. 

Row 3 — LEFT: Fw 200 C-1 Condor elegant FOUR engine long slim airliner bomber with single tail, above stormy Atlantic convoy. RIGHT: Ju 88 A-1 twin prop single fin glazed bomber nose white spinners diving over harbor. Exactly two columns three rows. All are multi-engined. Paint the right number of propellers on the wings.

### prop-ger-08.png

参考图 `air-04.png`　布局 2 × 2　涂装 3

Row 1 — LEFT: Ju 88 A-4 twin prop green glazed bomber white band, over a snowy port. RIGHT: He 111 H-6 two prop oval wings asymmetric glazed rounded nose and torpedo, ocean waves. 

Row 2 — LEFT: He 111 H-16 two props sweeping broad wings and glazed rounded nose winter white above plains. RIGHT: Me 264 huge FOUR engine twin tail strategic bomber long span glazed nose over ocean dawn. Exactly two columns two rows. All multi-engine bombers, propellers only on wings.

### prop-ger-09.png

参考图 `air-04.png`　布局 2 × 3　涂装 3

Row 1 — LEFT: Do 217 E-2 Dornier twin radial straight wing twin tail glazed stepped nose over fjord. RIGHT: Do 217 E-4 Dornier twin radial twin tail with anti-ship glider under wing over Mediterranean. 

Row 2 — LEFT: Do 217 K-1 Dornier twin radial twin fins smooth glazed nose green over industrial river. RIGHT: Do 217 M-1 Dornier twin inline twin fins glazed rounded nose black belly over moonlit city. 

Row 3 — LEFT: Ju 188 A-2 Junkers twin engines with pointed wings tall SINGLE tail bulbous glazed nose over alpine peaks. RIGHT: He 177 A-5 Greif large heavy bomber TWO huge engine nacelles and single tail, glass nose, mottle camouflage, sea cliffs. Exactly two columns three rows. All twin-propeller bombers. Ensure each has one propeller on each wing and no propeller on the center fuselage.

### prop-gbr-01.png

参考图 `air-06.png`　布局 3 × 3　涂装 4

Row 1 — LEFT: Fury Mk I Hawker polished silver inline open biplane with red stripe, fixed gear over London. CENTER: Fury Mk II Hawker slender inline biplane with black checkers and spatted wheels, green hills. RIGHT: Hurricane Mk IIB/Trop Hawker with tropical filter desert brown large chin, over Suez canal. 

Row 2 — LEFT: Typhoon Mk Ia chunky inline early Typhoon huge chin intake framed car-door canopy over rail yard. CENTER: Tempest Mk II late CENTAURUS round radial engined Tempest green grey bubble top over jungle. RIGHT: Gladiator Mk II (Early) Gloster camouflaged radial biplane with fixed wheels and wires above snowy fjord. 

Row 3 — LEFT: Gladiator Mk II (Silver) Gloster polished metal biplane blue and yellow fuselage stripe over seaside bungalows. CENTER: Spitfire Mk IIa brown green Spitfire elegant elliptical wings black spinner banking over open fields. RIGHT: Spitfire Mk IIb cannon-armed Spitfire grey green with white spinner above a south coast lighthouse. Mind which are biplanes, which monoplanes. Three columns and three rows.

### prop-gbr-02.png

参考图 `air-06.png`　布局 3 × 3　涂装 4

Row 1 — LEFT: Spitfire Mk Vb (Std) elliptical wings brown green black spinner over southern England. CENTER: Spitfire F Mk XVI clipped wings bubble canopy sky band, grey green over bridges. RIGHT: Spitfire Mk Vc/trop tropical filter desert beige camouflage red spinner over pyramids. 

Row 2 — LEFT: Spitfire Mk Vc cannon elliptical wings dark grey green white spinner above cliffs. CENTER: Spitfire F Mk XVIIIe late Griffon long nose bubble cockpit red tail chevron above Sinai. RIGHT: Spitfire F Mk 22 late five blade prop silver elliptical fighter racing over Lake District. 

Row 3 — LEFT: Nimrod Mk I Nimrod naval silver inline biplane fixed wheels blue chevron over a carrier. CENTER: Nimrod Mk II swept silver biplane fixed wheels bold yellow stripes over chalk headland. RIGHT: Sea Gladiator Mk I Gloster radial biplane silver green with fixed gear over golden Malta. Three rows of three. First SIX Spitfire single engine fighters, then THREE biplanes with rigging.

### prop-gbr-03.png

参考图 `air-06.png`　布局 3 × 3　涂装 4

Row 1 — LEFT: Sea Hurricane Mk IB Sea Hurricane single seat dark slate and green, sky spinner above a convoy. CENTER: Sea Hurricane Mk IC Sea Hurricane cannon barrels yellow nose over carrier. RIGHT: Firebrand TF Mk IV Blackburn big single radial torpedo bomber, set back cockpit carrying large torpedo over surf. 

Row 2 — LEFT: Firefly F Mk I Fairey two separate canopies inline engine prominent chin radiator, over Norwegian fjord. CENTER: Firefly FR Mk V Fairey twin canopies underwing radiators and wing tanks blue and sky, over jungle. RIGHT: Seafire LF Mk.III naval Spitfire elliptical above rough sea. 

Row 3 — LEFT: Seafire F Mk XVII naval Spitfire bubble and clipped wing single prop, sunset cliffs. CENTER: Seafire FR 47 naval Spitfire late bubble contra-rotating prop on long nose, blue-and-beige over carrier. RIGHT: Sea Fury FB 11 Hawker radial fighter blue and cream with black-white stripes over Korean hills. All are single engine naval monoplanes. Three rows of three. No biplanes.

### prop-gbr-04.png

参考图 `air-06.png`　布局 3 × 3　涂装 4

Row 1 — LEFT: Chesapeake Mk I Vought dive bomber long canopy single radial engine camouflage over training field. CENTER: Blenheim Mk IV Bristol twin radial with stepped offset glass nose single fin over village. RIGHT: Beaufort Mk VIII Bristol twin radial bulky glazed nose and torpedo over sea. 

Row 2 — LEFT: Fulmar Mk.II Fairey long canopy two-seat single propeller blue grey above convoy. CENTER: Hurricane Mk IV Hawker single propeller tropical filter with two underwing cannons above desert oasis. RIGHT: Beaufighter Mk VIc Bristol twin radial heavy fighter short solid nose over fjord. 

Row 3 — LEFT: Beaufighter Mk X Bristol twin radial big nose carrying torpedo and rockets, invasion stripes above ships. CENTER: Beaufighter Mk 21 Australian twin radial in foliage green solid short nose above islands, blue-white roundels. RIGHT: Tempest Mk V (Vickers P) Hawker single inline fighter big chin, underwing long-barreled cannon pods against cloudy hills. Positions 1 4 5 9 have single prop. The others have two wing engines. Three rows of three.

### prop-gbr-05.png

参考图 `air-06.png`　布局 3 × 3　涂装 4

Row 1 — LEFT: Mosquito FB Mk VI Mosquito sleek wooden twin Merlin green grey flat gun nose, invasion stripes over Paris river. CENTER: Mosquito FB Mk XVIII Mosquito TseTse cannon under nose charging over Atlantic surf. RIGHT: Mosquito NF.Mk.II Mosquito matt black radar antennae above a moonlit city with searchlights. 

Row 2 — LEFT: Mosquito TR.Mk.33 naval Mosquito torpedo, dark slate & sky over aircraft carrier. CENTER: Brigand B 1 Bristol torpedo attack plane two large radials single tail, dark green over jungle. RIGHT: Whirlwind Mk I Westland stubby single seat fighter two close inline engines high tail in brown green, over Devon. 

Row 3 — LEFT: Welkin F.Mk.I Westland very long thin wings high altitude single cockpit twin Merlin over mountains. CENTER: Hornet Mk.III de Havilland polished silver twin engine single seat fighter red spinner pair, above Malaya. RIGHT: Swordfish Mk I Fairey open cockpit BIPLANE torpedo bomber with rigging fixed gear over naval base. Three rows of three. The first eight are twin prop planes, just one propeller on EACH wing. Last is a single-engine biplane.

### prop-gbr-06.png

参考图 `air-06.png`　布局 2 × 3　涂装 4

Row 1 — LEFT: Hampden Mk I Handley Page thin fuselage glazed deep cockpit narrow stick tail twin fins olive bomber over hills. RIGHT: Hampden TB Mk I twin fin Hampden torpedo bomber black belly slim high tail boom above waves. 

Row 2 — LEFT: Sunderland Mk IIIa Short large FOUR engine flying boat dark grey upper white hull and high wing over sea cliffs. RIGHT: Sunderland Mk V Short white FOUR engine flying boat high wing with floats over tropical port. 

Row 3 — LEFT: Wellington Mk Ic Vickers Wellington twin radial fabric bomber glazed turret nose brown green black belly above patchwork England. RIGHT: Wellington Mk Ic/L Vickers Wellington two radial glazed nose and dorsal aerial, dark camouflage under golden sunset over coast. Two columns three rows. Only the two Sunderlands in middle row have four engines. All others are twin-engined bombers.

### prop-gbr-07.png

参考图 `air-06.png`　布局 2 × 3　涂装 4

Row 1 — LEFT: Wellington Mk III Wellington bomber two radial cowlings nose turret geodesic skin and black belly over river. RIGHT: Wellington Mk X Wellington bomber twin engine desert sand and brown above North Africa. 

Row 2 — LEFT: Halifax B Mk IIIa Halifax heavy bomber FOUR radials twin square fins, over viaduct. RIGHT: Stirling B Mk I Stirling bomber FOUR radials and tall SINGLE fin deep fuselage, over windmills. 

Row 3 — LEFT: Stirling B Mk III Stirling FOUR engine single fin big body in black with brown green top banking at dusk. RIGHT: Lancaster B Mk I Avro Lancaster FOUR Merlin nacelles twin oval fins nose turret and glazed chin over English reservoirs. Two columns three rows. Four engines on each of the last four bombers. No prop on fuselage.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 2-column 3-row atlas with identical aspect ratio (32:27), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. There are two Short Stirling aircraft with an extra engine on the nearer wing. Edit the middle RIGHT panel and bottom LEFT panel ONLY. On EACH of those two planes, erase the middle of the three engines from the near wing projecting down to viewer-right. Replace it with smooth uninterrupted painted wing surface. Keep two spaced radial engines on the near wing and the original two on the far wing. Each of these planes needs exactly FOUR nacelles total, two on either side of the fuselage, symmetrical like the Halifax in middle left. All other panels and details are already correct, preserve exactly.

局部修订

Use case: precise-object-edit. Preserve this entire full bleed 2-column by 3-row atlas exactly as composed, same size 1366x1152, seams and painting style. Edit only the bottom RIGHT image, a single correction to add one missing engine to the Avro Lancaster near wing. The Lancaster now has two engines on the wing extending to the upper left, but only ONE engine on the wing extending to lower right. ADD a second engine pod with a spinning propeller to this foreground wing, in the space between the existing engine and the circular wing marking, around pixel (1125,978). Match the engine arrangement of the airplane directly above it. This way the Lancaster will have 4 engines, 2 per wing. Do not change or touch the other 5 panels, wing shapes or markings, no new text or borders.

### prop-gbr-08.png

参考图 `air-06.png`　布局 2 × 2　涂装 4

Row 1 — LEFT: Lancaster B Mk III Avro Lancaster four Merlin engines twin fins dark camouflage black belly carrying a cylindrical bomb low over a dam. RIGHT: Lincoln B Mk II Avro Lincoln longer angular glazed nose twin fins four inline engines over hills at sunrise. 

Row 2 — LEFT: Shackleton MR.Mk.2 Avro maritime patrol four contra-rotating propeller engines twin fins dark sea grey white over ocean and lighthouse. RIGHT: Washington B.Mk.I RAF Boeing B-29 superfortress polished silver single tailfin sleek glazed nose with British roundels, above white clouds. Two columns two rows. ALL FOUR engine heavy bombers. Two props on EACH wing. No propeller on central fuselage.

### prop-jpn-01.png

参考图 `air-11.png`　布局 3 × 3　涂装 5

Row 1 — LEFT: F1M2 Mitsubishi green silver two seat biplane floatplane large canoe float, above warship at sea. CENTER: A5M4 Claude open cockpit silver low monoplane red tail fixed spatted wheels, terraced hills. RIGHT: A6M2-N Rufe Zero pale grey with big central pontoon and two small outrigger floats over blue lagoon. 

Row 2 — LEFT: N1K1 Kawanishi Kyofu dark green mid wing radial fighter, huge central float and two wing floats above a lake. CENTER: A6M2 mod. 11 early Zero ivory with black cowl and red tailstripe over green mountains. RIGHT: A6M3 mod. 22 Zero long rounded tips green mottling over pale grey, cliffs. 

Row 3 — LEFT: A6M3 mod. 22Ko Zero long wing cannon dark green white band above coral island. CENTER: A6M5 Zero short round tips deep green black cowl, banking over a tiny carrier at sea. RIGHT: A6M5 Otsu Zero dark olive amber band brown spinner over Fuji. Only positions 1,3,4 are floatplanes. Others are landplanes. Three rows of three.

### prop-jpn-02.png

参考图 `air-11.png`　布局 3 × 3　涂装 5

Row 1 — LEFT: A6M5 Hei late Zero dark green black cowl wing guns over carrier. CENTER: A7M2 Reppu broad wing big orange prototype radial over Fuji. RIGHT: N1K1-Ja Shiden mid wing dark green prominent rounded cowl over harbour. 

Row 2 — LEFT: N1K2-Ja Shiden Kai low wing white band and drop tank over mountains. CENTER: Ki-10-I Perry silver open cockpit inline BIPLANE fixed wheels red arrow over pagoda. RIGHT: Ki-10-II Perry silver BIPLANE fixed wheels blue rudder stripe over rice paddies. 

Row 3 — LEFT: Ki-10-I C Perry green mottle open cockpit BIPLANE with wheel spats, yellow tail flash over stone bridge. CENTER: Ki-10-II C Perry silver BIPLANE spatted wheels red sunburst tail over sunset bay. RIGHT: Ki-44-I Shoki stocky radial fighter bare silver black anti glare red tail over airfield. Three rows by three columns. Biplanes ONLY in positions five through eight.

### prop-jpn-03.png

参考图 `air-11.png`　布局 3 × 3　涂装 5

Row 1 — LEFT: Ki-61-I Ko Hien inline long pointed nose silver black antiglare red fin above castle. CENTER: Ki-61-I Otsu Hien slim inline green brush patterns on silver white band over forest river. RIGHT: Ki-43-III Otsu Hayabusa slim green radial fighter bubble canopy yellow arrow above jungle peaks. 

Row 2 — LEFT: Ki-61-I Tei Hien inline solid deep olive red tail and white bands above city. CENTER: Ki-61-II Otsu Kai Hien longer inline engine, tall fin in silver red strips over volcano. RIGHT: Ki-100 Kawasaki compact RADIAL fighter low back dark green above golden farmlands. 

Row 3 — LEFT: Ki-61-I Hei Hien inline silver green mottling blue chevron above lake. CENTER: Ki-84 Otsu Hayate radial fighter chipped olive white fuselage flash over island. RIGHT: Ki-45 Tei Toryu TWIN ENGINE two seat fighter two propellers, single tail in green mottle above a port. Three rows of three. The Ki-61 Hien fighters have pointed inline engine noses with side exhaust stacks.

### prop-jpn-04.png

参考图 `air-11.png`　布局 3 × 3　涂装 5

Row 1 — LEFT: Ki-45 Otsu Toryu twin radial long cannon protruding blunt nose, green mottle over islands. CENTER: Ki-45 Ko Toryu twin engine silver red tail long cockpit over coast. RIGHT: Ki-45 Hei Toryu twin engine deep green white band, solid gun nose over mountains. 

Row 2 — LEFT: Ki-109 large heavy twin engine Ki-67 derivative with huge long cannon projecting from nose above fields. CENTER: J1N1 Gekko dark green long stepped cockpit swept nose, two engines in moonlight over city. RIGHT: Ki-102 Otsu Randy twin engines brown green camo large nose cannon over jungle. 

Row 3 — LEFT: Ki-108 Kai twin prop long thin wings pressurized cockpit silver dark nose high clouds. CENTER: J5N1 Tenrai two radial engines green low wing single seat over volcano. RIGHT: J7W1 Shinden unique canard fighter with pointed empty nose small front wings, TWO vertical fins on outer swept rear wings, SINGLE REAR PUSHER propeller behind cockpit, over coast. First eight have TWO radial propellers, one per wing and single fin. Last panel is a J7W Shinden pusher canard, NO propeller at front. Three rows three columns.

### prop-jpn-05.png

参考图 `air-11.png`　布局 3 × 3　涂装 5

Row 1 — LEFT: J2M3 Raiden single bulky barrel shape dark green aircraft with yellow lightning bolt over harbor. CENTER: J2M5 Raiden cigar shaped green fighter orange band in climb towards sunbeams. RIGHT: Ki-83 twin prop heavy long sleek dark green fighter with white bands over mountains. 

Row 2 — LEFT: B5N2 Kate low wing long greenhouse torpedo bomber dark green silver belly over sea. CENTER: D3A1 Val fixed spatted wheels long canopy white black cowl red tail diving, carrier below. RIGHT: B6N1 Model 11 Jill torpedo bomber swept tall tail dark green, orange cowl over atoll. 

Row 3 — LEFT: B6N2 Model 12 Jill torpedo bomber green yellow band low over waves near ship. CENTER: B6N2a Model 12Ko Jill long canopy torpedo bomber underside radar aerials banking over islands. RIGHT: D4Y1 Suisei slim inline long nose green dive bomber over beach. Three by three. Only plane three has two propellers.

### prop-jpn-06.png

参考图 `air-11.png`　布局 2 × 3　涂装 5

Row 1 — LEFT: D4Y2 Suisei slender pointed inline spinner long canopy diving over blue sea. RIGHT: D4Y3 Ko Suisei RADIAL light cowl, dark green with white band and rockets above naval base. 

Row 2 — LEFT: Firefly F Mk I (TH) Thai Royal Navy Fairey Firefly long inline engine TWO separate canopies blue-grey Thai red white blue roundels over Bangkok. RIGHT: P1Y1 mod. 11 Ginga sleek TWIN prop bomber glazed nose green over tropical fleet. 

Row 3 — LEFT: B7A2 Ryusei inverted gull wings single radial large torpedo, yellow spinner over islands. RIGHT: Ki-93-I Ko twin engine attack aircraft, long cannon under boat shaped belly, bronze green over mountains. Two columns, three rows. The first three have one prop, the fourth and sixth are twin engine.

### prop-jpn-07.png

参考图 `air-11.png`　布局 2 × 3　涂装 5

Row 1 — LEFT: B-33 (ID) Indonesian Avia B-33 Il-10 low wing armored grey green attack plane with inline engine, red and white Indonesian fin flag above volcano. RIGHT: Ki-32 Kawasaki Mary inline single engine long canopy fixed spats in tan green over rice fields. 

Row 2 — LEFT: Ki-21-Ia Sally early two radial bomber rounded glazed nose brown and green over river delta. RIGHT: H6K4 Mavis FOUR props parasol high wing flying boat twin tail long thin hull below over coral sea. 

Row 3 — LEFT: G4M1 Betty long fat cigar body dark green twin radial engines glazed nose over tropical bay. RIGHT: H8K2 Emily huge four radial high-wing green flying boat deep boat hull over white surf. Two columns three rows. First row single engine, middle left and lower left twin prop. Both right lower panels show four engine flying boats.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 2-column 3-row atlas with identical aspect ratio (32:27), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. Please remove one erroneous extra engine from each of the two flying boats in the RIGHT column. In the middle-right scene, on the silver H6K4 delete the center engine directly above the hull (third engine from left) and continue clean yellow leading edge in its place. In bottom-right scene on the green H8K2 delete the middle engine of the three on viewer-right, restoring clean wing and sky behind. BOTH boats need exactly FOUR engines total, grouped in two pairs of two, 2 on left and 2 on right, with a clear gap over the hull and no fifth engine. Preserve the flying boats, hull struts, wing shapes, and the other four scenes. All other panels and details are already correct, preserve exactly.

### prop-jpn-08.png

参考图 `air-11.png`　布局 2 × 2　涂装 5

Row 1 — LEFT: Ki-49-I Donryu early silver and green mottle, clear stepped nose over chalky gorge. RIGHT: Ki-49-IIa Donryu brown green mottled amber spinner, glazed cockpit above jungle rail. 

Row 2 — LEFT: Ki-49-IIb Donryu solid deep olive with red tail flash, dorsal turret, above a port at sunset. RIGHT: Ki-49-IIb/L Donryu dark green with white band and yellow leading edges, approaching sunlit clouds over islands. Two by two. All are Nakajima Ki-49 Helen mid wing bombers with a single large fin, TWO radial engines and glazed nose. Different angles and paint.

### prop-jpn-09.png

参考图 `air-11.png`　布局 2 × 2　涂装 5

Row 1 — LEFT: G5N1 Shinzan long silver FOUR propeller bomber twin fins over distant Fuji. RIGHT: Ki-67-I Ko Hiryu compact twin radial olive with round glass nose over tropical coast. 

Row 2 — LEFT: Ki-67-I Otsu Hiryu twin radial dark green red stripes dorsal turret over a stormy harbor. RIGHT: G8N1 Renzan large FOUR engines single tall fin orange prototype bomber with glazed nose and dark cowls, over mountain airfield. Two by two. Top left and bottom right MUST have FOUR engines. Other two are twin engine Mitsubishi bombers.

局部修订

Use case: precise-object-edit. This image is an existing aircraft painting atlas. Return the ENTIRE same 2-column 2-row atlas with identical aspect ratio (16:9), equal cells, exact same hard seams, no borders or text and no cropping. Preserve the original vintage gouache and ink painting, weathered paper grain, lighting and colors. Edit only as follows. Correct just the ORANGE bomber in the lower right panel. Remove the middle of THREE engine pods (and its propeller) from the orange wing in the foreground projecting to lower right, continuing the smooth orange metal surface and yellow leading edge there. Leave TWO evenly spaced engine pods on this wing, a matching pair to the two on the far wing. It must have FOUR engines total, two per side like the silver plane at top left. Keep the other three panels identical. All other panels and details are already correct, preserve exactly.

### prop-ussr-01.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: Yak-1 (19) early Yakovlev high back black-green red spinner over birch forest. CENTER: Yak-9 olive and black low back white spinner over wheat fields. RIGHT: Yak-9B grey blue camouflage red tail, banking across bridge and river. 

Row 2 — LEFT: Yak-9T long protruding nose cannon grey white lightning flash, above railway. CENTER: Yak-9K heavy muzzle brake, dark blue-grey white tail stripe, autumn fields. RIGHT: Yak-9U clean long nose smooth cowling silver spinner above sea of clouds. 

Row 3 — LEFT: Yak-3P all vivid red aerobatic finish with white edged stars above a parade airfield. CENTER: Yak-9P polished silver Soviet fighter red stripes against pine-clad mountains. RIGHT: Yak-9UT two tone gray blue, tricolor spinner, white bordered stars over Baltic coast. Nine distinct Yakovlev slim inline-engined WWII fighter monoplanes, vary bank and backgrounds in each. Three rows of three.

### prop-ussr-02.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: I-16 type 5 Ishak stubby radial small enclosed cockpit early olive black cowl over wheat. CENTER: MiG-3-15 MiG sleek long inline nose white with red arrow above snowy Moscow. RIGHT: I-16 type 18 Ishak stubby radial open cockpit green yellow band over birch valley. 

Row 2 — LEFT: I-16 type 24 Ishak chunky radial open cockpit red cowling over river bridge. CENTER: MiG-3-15 (BK) MiG slim long inline green black with underwing gun pods above factories. RIGHT: MiG-3-34 MiG inline silver white and black sunburst over forest lake. 

Row 3 — LEFT: I-16 type 27 Ishak stubby radial olive with red tail, protruding wing guns, above port. CENTER: I-185 (M-82) Polikarpov broad radial cowling dark olive fighter red spinner over dawn hills. RIGHT: I-225 Mikoyan very long inline nose and rear canopy silver red spinner above sea of cloud. All single engine monoplanes, no biplanes, no jets. Three by three.

### prop-ussr-03.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: I-15 WR Polikarpov gull top wing BIPLANE radial engine fixed wheels olive over river. CENTER: I-15 M-22 gull upper wing BIPLANE stubby radial red cowling over grass runway. RIGHT: I-15 M-25 gull upper wing BIPLANE winter white with skis over woods. 

Row 2 — LEFT: I-15bis straight upper wing BIPLANE fixed gear green with yellow bands, autumn. CENTER: LaGG-3-8 LaGG slim inline black spinner green black camouflage above factory chimneys. RIGHT: LaGG-3-11 LaGG inline winter white red spinner with underwing rockets above railway. 

Row 3 — LEFT: LaGG-3-66 LaGG inline white tail flash pale blue belly above Black Sea. CENTER: La-5 Lavochkin radial high back wooden dark green black white band above city. RIGHT: La-5F Lavochkin radial cut back canopy red nose white arrow over wheat. Only first four are biplanes. Three columns three rows.

### prop-ussr-04.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: La-7B-20 Lavochkin short radial grey with red cowling white wing tips over autumn. CENTER: Po-2 Polikarpov open cockpit BIPLANE radial fixed wheels army green above summer fields. RIGHT: Po-2 Night Witch Polikarpov dark wood BIPLANE open cockpits with female aviator silhouetted, moonlit flames. 

Row 2 — LEFT: BB-1 Sukhoi early light bomber single radial long canopy dark olive over birch groves. CENTER: Su-2 MV-5 Sukhoi single radial with dorsal turret two seat black green camo over railway. RIGHT: Su-2 TSS-1 Sukhoi single radial rear gunner whitewash winter over snowy bridge. 

Row 3 — LEFT: Su-2 (M-82) Sukhoi large single radial fully faired turret and yellow stripe over steppes. CENTER: Pe-3 (e) Petlyakov twin inline engines TWIN FINS green fighter above icy mountains. RIGHT: Pe-3 Petlyakov two inline props twin fins grey and sand above broad river. Only top middle and top right are biplanes. Only last two have twin engines. Three rows of three.

### prop-ussr-05.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: Yak-2 KABB Yakovlev twin engines twin fins, greenhouse cockpit and ventral pod, olive over fields. CENTER: IL-2 (1941) Shturmovik single seat inline black green cowling above trenches. RIGHT: IL-2 (1942) Shturmovik armored single seat inline winter white with underwing rockets above a railway. 

Row 2 — LEFT: IL-2-37 Shturmovik single prop with two long underwing gun pods, over tank columns. CENTER: Pe-3bis Petlyakov twin inline engines and twin tail fins, white band above snowy peaks. RIGHT: IL-2M (1943) Shturmovik two seat glass canopy green black trolley tracks below. 

Row 3 — LEFT: IL-2M type 3 Shturmovik rear swept outer wings two seat camouflage grey brown over river. CENTER: Su-6 (M-71F) Sukhoi attack bulky RADIAL engine and long cannons dark green above clouds. RIGHT: Su-6 (AM-42) Sukhoi attack long INLINE engine two seat olive brown above woods. Only 1 and 5 have twin engines. Show broad armored wings and prominent oil cooler intake above spinner of the Il-2. Three rows three columns.

### prop-ussr-06.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: IL-10 armoured single inline prop attack green two seat above wheat fields. CENTER: IL-10 (1946) armoured single inline prop two seat grey and green red nose over industrial rail yard. RIGHT: SB 2M-100A Tupolev twin engine high wing glass nose silver bomber above mountains. 

Row 2 — LEFT: SB 2M-103 Tupolev twin engine bomber olive rounded glazed nose above farms. CENTER: Yak-4 Yakovlev light bomber twin fins two inline engines black green above river. RIGHT: Ar-2 Arkhangelsky two inline propellers streamlined bomber glass front in winter. 

Row 3 — LEFT: SB 2M-103U MV-3 Tupolev twin engine glass nose with dorsal turret dark green over snowy pines. CENTER: SB 2M-105 Tupolev twin inline bombardier glass nose silver white tips above old city. RIGHT: SB 2M-103U Tupolev twin engine glazed nose olive black upper blue belly over marshes. First two are Il-10 single prop attack aircraft. Remaining seven are twin engine, no propeller in the middle. Three by three.

### prop-ussr-07.png

参考图 `air-09.png`　布局 3 × 3　涂装 6

Row 1 — LEFT: SB 2M-103 MV-3 Tupolev bomber glazed nose green and brown with dorsal turret over birch hills. CENTER: DB-3B Ilyushin blunt glass nose long body twin radial single fin dark green over steppe. RIGHT: IL-4 Ilyushin pointed glazed nose long wings torpedo bomber over Arctic convoy. 

Row 2 — LEFT: Pe-2-1 Petlyakov twin fins glazed nose dark green white band above city bridge. CENTER: Pe-2-31 Petlyakov twin fins olive black and red spinners over golden farmland. RIGHT: Pe-2-83 Petlyakov twin fins winter white camouflage above railway viaduct. 

Row 3 — LEFT: Yer-2 (M-105) Yermolayev long range bomber inverted gull wing twin tail olive with glazed nose above clouds. CENTER: Yer-2 (M-105R) LU Yermolayev gull wing twin fins black belly winter top above frozen port. RIGHT: Yer-2 (M-105) TAT Yermolayev inverted gull twin fins dorsal turret camo above sunrise forest. All TWIN engine bombers with two propellers, one on each wing. Three by three.

### prop-ussr-08.png

参考图 `air-09.png`　布局 2 × 3　涂装 6

Row 1 — LEFT: Yer-2 (M-105R) TAT Yermolayev inverted gull twin fin long bomber dorsal turret dark olive above storm sunset. RIGHT: Pe-2-110 Petlyakov glass nose twin fins grey green red spinners above train. 

Row 2 — LEFT: Pe-2-359 Petlyakov twin fins glazed cockpit white stripes over coastal cliffs. RIGHT: Pe-8 Petlyakov huge FOUR engines single tail long body stepped nose above snowy city. 

Row 3 — LEFT: Yer-2 (ACh-30B) (e) Yermolayev inverted gull wing diesel engines twin fins olive over mountain valley. RIGHT: Yer-2 (ACh-30B) (l) Yermolayev long bomber inverted gull twin fins light grey nose and red spinners above a lake. Exactly two columns three rows. All twin-engine with two propellers except the FOUR engine Pe-8.

### prop-ussr-09.png

参考图 `air-09.png`　布局 2 × 2　涂装 6

Row 1 — LEFT: Tu-2S (7) Tupolev twin radial bomber twin fins glazed tip green black above city rooftops. RIGHT: Tu-2S (1) Tupolev twin radial bomber twin fins two tone grey white rudders above railway. 

Row 2 — LEFT: Tu-2S (8) Tupolev twin radial bomber twin fins brown green yellow bands over fall forest. RIGHT: Tu-4 large silver Soviet B-29 style Superfortress with FOUR engines single tail glazed nose and red stars above Volga. Two by two. First three are twin-engine Tu-2 bombers. Last has FOUR propellers, two per wing.

