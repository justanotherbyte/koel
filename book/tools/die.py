"""Rebuild the landing-page die artwork with python3 book/tools/die.py."""
from collections import defaultdict
from contextlib import contextmanager
from math import hypot
from pathlib import Path
from random import Random

rng = Random(1571)
svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="920" height="786" '
       'viewBox="0 0 920 786" preserveAspectRatio="xMidYMid slice">',
       '<title>Silicon die with copper memory banks and lilac metal interconnects</title>']
ink = '#251d2c'
grid = 'url(#substrate)'


def n(v):
    return f'{v:.2f}'.rstrip('0').rstrip('.') if not isinstance(v, int) else str(v)


def rect(x, y, w, h, fill):
    svg.append(f'<rect x="{n(x)}" y="{n(y)}" width="{n(w)}" height="{n(h)}" fill="{fill}"/>')


def stroke(d, color, width):
    svg.append(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{n(width)}"/>')


def line(x, y, x2, y2, color, width):
    stroke(f'M{n(x)} {n(y)}L{n(x2)} {n(y2)}', color, width)


def path(points):
    return 'M' + ' '.join(f'{n(x)},{n(y)}' for x, y in points)


@contextmanager
def pattern(name, w, h):
    svg.append(f'<pattern id="{name}" patternUnits="userSpaceOnUse" width="{w}" height="{h}">')
    yield
    svg.append('</pattern>')


# Batch the microscopic rectangles by material within each deposition layer.
def shapes(by_color):
    for color, rectangles in by_color.items():
        d = ''.join(f'M{n(x)} {n(y)}h{n(w)}v{n(h)}h{n(-w)}z' for x, y, w, h in rectangles)
        svg.append(f'<path fill="{color}" d="{d}"/>')


def make_patterns():
    with pattern('substrate', 24, 20):
        rect(0, 0, 24, 20, '#1c1b29')
        rect(7, 5, 5, 10, '#151721')
        rect(18, 10, 6, 5, '#30232c')
        stroke('M0 0H24M0 5H24M0 10H24M0 15H24', '#666274', .56)
        stroke('M0 0V20M6 0V20M12 0V20M18 0V20', '#a799ac', .65)
        stroke('M1 0V20M13 0V20M0 11H24', '#4d4359', .68)

    # Each copper word line contains pairs of diffusion islands, contacts and
    # a dark isolation trench. Different arrays run the word lines either way.
    for name, pitch, cell_h, horizontal in [('word', 6.1, 3.85, False),
                                             ('dense', 5.65, 3.15, False),
                                             ('row', 6.3, 5.45, True)]:
        w, h = round(pitch * 6, 2), round(cell_h * 7, 2)
        with pattern(name, w, h):
            rect(0, 0, w, h, '#942b24')
            base, cells, contacts = defaultdict(list), defaultdict(list), defaultdict(list)
            for col in range(6):
                for row in range(7):
                    x, y = col*pitch, row*cell_h
                    cells[rng.choice(['#b03e30', '#bf503d', '#9f3027', '#c25133'])].append(
                        (x+pitch*.12, y+.27, pitch*.57, cell_h*.83))
                    cells[rng.choice(['#7c261d', '#682122', '#ae3f33'])].append(
                        (x+pitch*.73, y+.38, pitch*.23, cell_h-.75))
                    contacts[rng.choice(['#dc8165', '#d87c6d', '#9b3728', '#be5239'])].append(
                        (x+pitch*.25, y+cell_h*.28, pitch*rng.uniform(.09, .30), cell_h*rng.uniform(.22,.48)))
                base['#6e211c'].append((col*pitch, 0, pitch*.22, h))
            shapes(base)
            shapes(cells)
            shapes(contacts)
            for col in range(6):
                x = col*pitch
                line(x+.26, 0, x+.26, h, '#743022', .55)
                if not horizontal:
                    line(x+pitch*.74, 0, x+pitch*.74, h, '#df8562', .35)
            for row in range(7):
                yy = row*cell_h
                stroke(f'M0 {n(yy+.1)}h{n(w)}', '#7d302c', .42)
                for col in range(6):
                    xx = col*pitch
                    line(xx+pitch*.28, yy+.4, xx+pitch*.28, yy+cell_h*.88, '#e48469', .42)
                    line(xx+pitch*.48, yy+cell_h*.54, xx+pitch*.82, yy+cell_h*.54,
                         rng.choice(['#822e29', '#c2624c', '#7f3025']), .53)
            if horizontal:
                for row in range(7):
                    y = row*cell_h
                    line(0, y+.56, w, y+.56, '#58222a', 1.8)
                    line(0, y+1.5, w, y+1.5, '#d7694a', .48)

    for name, w, h, strong in [('mesh', 6.05, 5.97, True), ('silk', 4.1, 3.15, False),
                                ('ladder', 17.8, 5.86, False)]:
        with pattern(name, w*4, h*4):
            rect(0, 0, w*4, h*4, '#d8bcf2' if strong else '#cab0de')
            for i in range(4):
                x, y = w*i, h*i
                rect(x+.54, 0, w*.41, h*4, rng.choice(['#e6cbf6', '#d8bdf0', '#cdb1e5']) if strong else '#ccb3e1')
                line(x+.48, 0, x+.48, h*4, '#765c8d' if strong else '#b099be',
                     1.25 if strong else .59)
            for i in range(4):
                y = h*i
                line(0, y+.65, w*4, y+.65, '#8d739e' if name != 'silk' else '#c6acd1',
                     1.18 if name != 'silk' else .48)
                line(0, y+1.37, w*4, y+1.37, '#edcfee', .39)
                if strong:
                    line(0, y+2.1, w*4, y+2.1, '#c2a7d3', .62)
                    for j in range(4):
                        rect(w*j+.15, y+.24, 1.1, 1, '#77637e')

    for name, stops in [
        ('metalA', ['#dfbdca', '#e7c4d0', '#ab90a5', '#c0a7bd', '#f1d5e2']),
        ('metalB', ['#bfa5c8', '#dec6dd', '#e6b8b9', '#a98f9f', '#eed2dd']),
        ('power', ['#d1b2e1', '#e1c9ee', '#c9aed6', '#e9cadf', '#f2d0ca'])]:
        svg.append(f'<linearGradient id="{name}" x2=".87" y2=".4">')
        for pos, color in zip([0, .28, .55, .72, 1], stops):
            svg.append(f'<stop offset="{pos}" stop-color="{color}"/>')
        svg.append('</linearGradient>')
    svg.append('<linearGradient id="oxide" x2=".29" y2="1">')
    for at, color, alpha in [(0,'#d57974',.07),(.18,'#f8bac4',.11),
                             (.43,'#680e18',.15),(.67,'#d78f86',.10),
                             (.85,'#621e21',.14),(1,'#e8a199',.07)]:
        svg.append(f'<stop offset="{at}" stop-color="{color}" stop-opacity="{alpha}"/>')
    svg.append('</linearGradient>')
    with pattern('grain', 67, 61):
        # Thin film and etch variation breaks the uniform sheen of large metal faces.
        grains = defaultdict(list)
        for _ in range(750):
            color = rng.choice(['#fff2ee', '#ffcdd5', '#43222e', '#291b39'])
            grains[color].append((rng.uniform(0,67), rng.uniform(0,61),
                                  rng.uniform(.35,2), rng.uniform(.28,1.05)))
        shapes(grains)
    for i in range(4):
        svg.append(f'<g id="contact{i}">')
        dx = i + 1.5
        d = path([(0,2.7),(1.45,2.7),(2.7,1.45),(2.7,0),(2.7+dx,0)])
        stroke(d, '#814d64', 1.5)
        stroke(d, '#e4bdd7', .97)
        rect(dx+1.6,-.72,1.5,1.65,'#f0d4e5')
        rect(dx+2,-.38,.65,.75,'#8e6a7e')
        svg.append('</g>')
        logic_pattern(i)
    with pattern('sense', 46, 79):
        rect(0,0,46,79,grid)
        for i in range(6):
            y = i*13.15 + rng.uniform(0,.8)
            d = path([(0,y+3.4),(12,y+3.4),(13.4,y+2),(24,y+2),
                      (25.9,y+3.9),(37,y+3.9),(38,y+2.9),(46,y+2.9)])
            stroke(d,'#9f7d95',5.7)
            stroke(d,'#e2bad5',4.5)
            for x in [1.5,7,13,18,24,29,35,40,44]:
                w = rng.uniform(1.6,3.6)
                top = y+rng.uniform(.5,1.7)
                rect(x,top,w,rng.uniform(3.1,5),'#a64336')
                rect(x+.3,top+.4,w*.46,1.35,'#d58a74')
                rect(x+.15,top+2.1,w*.72,1.25,'#7e2731')
                if rng.random() < .62:
                    rect(x+.5,y+7.3,w*.71,rng.uniform(2,3.8),'#4d313e')
                    rect(x+.62,y+8,w*.6,.8,'#b393ab')
    with pattern('pins', 12.45, 12):
        rect(0,0,12.45,12,grid)
        rect(.4,.5,4.6,10.6,'#45303a')
        rect(1,1,3.2,5.4,'#af3c26')
        rect(1.2,1,1.8,1.2,'#e6a18f')
        rect(2.2,7.9,2.8,1.1,'#c38e90')
        stroke('M6.4 0v5.3l1.2 1.2v5.5','#d5b0c4',1.55)
        rect(8.5,.2,2,2.8,'#ae7e8c')
        rect(9,5.6,2.8,3.1,'#9b432f')
    with pattern('fingers', 57, 32):
        rect(0,0,57,32,grid)
        for x, w in [(0,10), (10,12), (22,9), (31,14), (45,12)]:
            rect(x,1,w-.9,29,'#967696')
            rect(x+1,1.6,w-2.8,29,'#34252a')
            rect(x+2.6,5.6,w-4.8,8.1,'#9b3222')
            rect(x+2.9,3.3,w-6.2,2.1,'#584448')
            rect(x+2.3,16.8,w-5.1,10.9,'#8a3529')
            rect(x+3.8,18,w-7,8,'#621e1a')
            rect(x+2.2,28,w-6,1.2,'#b86d56')
            line(x+1.3,3,x+1.3,28,'#f4c4c5',1.25)
            stroke(path([(x+w-2,4),(x+w-2,12),(x+w-3.2,13.2),(x+w-3.2,16),
                         (x+w*.46,16)]),'#d8aec5',1.45)
            line(x+1.7,14,x+w*.64,14,'#edb0aa',1.4)
            for yy in (4,8,12,19,24,27):
                rect(x+2.9,yy,rng.uniform(1,3.4),1.15,rng.choice(['#cd6b51','#e7a48e','#602a2b']))
                rect(x+w-2.5,yy+.9,.95,1.3,'#f0d5de')
        line(0,.5,57,.5,'#e2bdd3',1)
        line(0,30.6,57,30.6,'#aa7794',1.6)


def logic_pattern(i):
    # Separate masks for diffusion, metal fingers and their bright contact cuts.
    with pattern('logic'+str(i), 108, 56):
        rect(0, 0, 108, 56, grid)
        for y, height in [(0, 12), (13, 15), (29, 10), (40, 15)]:
            wells, metal, cuts = defaultdict(list), defaultdict(list), defaultdict(list)
            x = -2
            while x < 108:
                width = rng.choice([3.5, 4.5, 5.5, 6.5, 8, 9, 12])
                length = min(width, 109-x)
                if length > 2 and rng.random() > .12:
                    top = y + rng.choice([.8, 1.4, 3])
                    body_h = rng.uniform(.5, .94)*height
                    wells[rng.choice(['#74352d', '#aa3a27', '#a44b3b', '#b9553f',
                                      '#632d30'])].append((x+.8, top, length-1.8, body_h))
                    metal[rng.choice(['#e9bcc9', '#e4c5e2', '#d09692', '#bd97ac',
                                      '#e1bfd1'])].append((x, y, rng.uniform(1.35, 2.8), height))
                    metal[rng.choice(['#d49387', '#deafaa', '#b4889c'])].append(
                        (x+.6, top+body_h*.69, length*.84, rng.uniform(1, 2.3)))
                    for j in range(1 if length < 6 else 2):
                        dx = x+1.3+j*length*.39
                        metal[rng.choice(['#edc3d7', '#c7a6d2', '#dcafb9', '#e0c5dc'])].append(
                            (dx+.33, top+body_h*.6, .84, body_h*.35))
                        metal['#f5d7e1'].append((dx+.29, top+body_h*.66, length*.22, .51))
                        cuts[rng.choice(['#b34f31', '#f5b195', '#7b4143'])].append(
                            (dx+.4, top+body_h*.15, .75, 1.4))
                        cuts[rng.choice(['#552d34', '#69291d', '#cb5b36', '#dd8566'])].append(
                            (dx, top+1, length*.25, body_h*.39))
                        cuts[rng.choice(['#e4cddd', '#eaac99', '#de8e73'])].append(
                            (dx, top+body_h*.62, rng.uniform(.6, 1.65), .82))
                x += width
            shapes(wells)
            shapes(metal)
            shapes(cuts)
            # Dog-legged contacts and landing pads bridge neighbouring cells.
            # Their discontinuities leave the lower layer visible through the metal.
            for x in range(2,105,9):
                yy = y + (x % 7)*.67 + 1
                svg.append(f'<use href="#contact{x%4}" x="{x}" y="{n(yy)}"/>')
            line(0, y+.3, 108, y+.3, '#d2b1c6', 1.1)
            line(0, y+height-.1, 108, y+height-.1, '#644b5d', .6)


def island(x, y, w, h, style=0, vertical=False):
    svg.append(f'<g transform="translate({x} {y})">')
    rect(-.4, -.5, w+.8, h+1, '#cbacb9')
    rect(0, 0, w, h, ink)
    if vertical:
        svg.append(f'<g transform="translate({w} 0) rotate(90)">')
        rect(.8, .8, h-1.6, w-1.6, f'url(#logic{style})')
        svg.append('</g>')
    else:
        rect(.8, .8, w-1.6, h-1.6, f'url(#logic{style})')
    svg.append('</g>')


def frame(x, y, w, h, thick):
    rect(x-thick-1, y-thick-1, w+2*thick+2, h+2*thick+2, '#32232f')
    rect(x-thick, y-thick, w+2*thick, h+2*thick, '#a184a2')
    rect(x-thick+.65, y-thick+.65, w+2*thick-1.3, h+2*thick-1.3, '#d6b9dd')
    rect(x-1.2, y-1.1, w+2.4, h+2.2, '#55333f')


def copper(x, y, w, h, texture='dense', rows=(), columns=(), rim=2):
    frame(x, y, w, h, rim)
    svg.append(f'<g transform="translate({x} {y})">')
    rect(0, 0, w, h, f'url(#{texture})')
    if texture == 'dense' and (y < 0 or y == 702):
        svg.append('<g opacity=".44">')
        for xx in range(1,w,3):
            line(xx,0,xx,h,'#9d78b3',.94)
        svg.append('</g>')
    if texture == 'word':
        svg.append('<g opacity=".25">')
        rect(0,0,w,h,'#a70f08')
        svg.append('</g>')
        # Bank select lines are irregularly pitched, but span the full array.
        xx = 1.5
        while xx < w:
            color = rng.choice(['#471219', '#59140e', '#691b12'])
            line(xx-1.0, 0, xx-1.0, h, '#a13b24', 1.3)
            line(xx, 0, xx, h, color, rng.uniform(1.5, 2.35))
            line(xx+1.25, 0, xx+1.25, h, rng.choice(['#ce7e74', '#e8b3b1', '#ce8076']), 1.02)
            line(xx+2.08, 0, xx+2.08, h, '#af5948', .52)
            xx += rng.choice([5.5, 6, 7, 8.5, 10, 12])
    svg.append(f'<g opacity="{.38 if texture == "word" else .75}">')
    rect(0,0,w,h,'url(#oxide)')
    svg.append('</g>')
    for yy in rows:
        line(0, yy-.65, w, yy-.65, '#592a2a', 1.25)
        line(0, yy+.18, w, yy+.18, '#e0bac7', 1.23)
        line(0, yy+1.05, w, yy+1.05, '#9e5f62', .58)
    for xx in columns:
        line(xx-.85, 0, xx-.85, h, '#702d2e', 1.4)
        line(xx+.25, 0, xx+.25, h, '#d59eae', 1.1)
    svg.append('</g>')


def lilac(x, y, w, h, texture='silk', rows=(), columns=()):
    svg.append(f'<g transform="translate({x} {y})">')
    rect(-1.8, -1.5, w+3.5, h+3, '#382937')
    rect(0, 0, w, h, f'url(#{texture})')
    for yy in rows:
        line(0, yy, w, yy, '#8e7896', 1)
        line(0, yy+1, w, yy+1, '#e3cbe9', .55)
    for xx in columns:
        line(xx, 0, xx, h, '#8e7596', .97)
        line(xx+1, 0, xx+1, h, '#e4ccea', .55)
    svg.append('</g>')


def offset(points, distance):
    # Intersect the offset segments so every track keeps its pitch in the turns.
    normals = []
    for (x, y), (a, b) in zip(points, points[1:]):
        length = hypot(a-x, b-y)
        normals.append(((y-b)/length, (a-x)/length))
    result = []
    for i, (x, y) in enumerate(points):
        ax, ay = normals[max(0, i-1)]
        bx, by = normals[min(i, len(normals)-1)]
        scale = distance / (1 + ax*bx + ay*by)
        result.append((x+(ax+bx)*scale, y+(ay+by)*scale))
    return result


def bus(points, count=3, pitch=2.6, broad=False):
    # A dark trench separates conductors. The edge glint is on one side only.
    stroke(path(points), '#28212e', count*pitch+1.45)
    for j in range(count):
        d = (j-(count-1)/2)*pitch
        wire = offset(points, d)
        width = pitch * (.77 if broad else rng.uniform(.61, .80))
        shade = rng.choice(['url(#metalA)', 'url(#metalB)', '#d2b9ce', '#e1bfcc'])
        if len(points) == 2:
            shade = '#d4b7cd'
        stroke(path(wire), shade, width)
        stroke(path(offset(points, d-width*.30)), '#f1d4df', .38)
        stroke(path(offset(points, d+width*.33)), '#987e91', .44)


def strap(points, width, shade='url(#power)'):
    # The reference mixes narrow signal traces with wider, tapped power straps.
    stroke(path(points), '#57404f', width+1.4)
    stroke(path(points), shade, width)
    stroke(path(offset(points, -width*.35)), '#eed0e5', .6)
    stroke(path(offset(points, width*.36)), '#c296ad', .7)


svg.append('<defs>')
make_patterns()
svg.append('</defs>')
rect(0, 0, 920, 786, grid)

# The exposed base lattice shows through in gaps between the cell islands.
logic = [
    (-7,-13,43,101), (54,-7,116,61), (159,-8,139,43), (266,-9,231,34),
    (309,28,182,43), (535,-9,263,39), (745,-14,184,41), (540,32,168,31),
    (748,25,44,77), (535,62,35,82), (608,62,37,243), (649,61,54,232),
    (704,61,85,46), (724,167,69,22), (536,280,112,36), (708,158,16,136),
    (55,131,96,20), (48,143,50,155), (99,140,50,160), (39,304,109,33),
    (30,382,112,46), (146,382,121,47), (251,398,43,38), (-8,479,89,32),
    (80,459,77,47), (85,494,23,149), (-4,635,109,22), (99,613,66,50),
    (-7,667,110,55), (2,728,46,66), (112,680,19,48),
    (316,438,67,37), (382,427,61,45), (441,462,76,18), (467,441,48,27),
    (322,413,58,32), (790,294,141,53), (557,335,80,31), (666,405,263,158),
    (751,363,179,42), (64,333,59,61), (216,475,48,87), (199,552,71,129),
    (267,478,253,28), (262,504,37,170), (300,506,55,72), (300,580,57,97),
    (357,505,90,65), (359,572,85,46), (360,621,54,54), (446,501,70,136),
    (166,685,243,25), (170,699,12,85), (397,686,12,98), (450,677,174,29),
    (464,695,134,36), (464,733,170,35), (464,770,165,27), (595,587,29,87),
    (626,681,92,31), (675,730,235,57), (708,699,217,34), (744,585,192,25),
]
for i, (x,y,w,h) in enumerate(logic):
    island(x,y,w,h,i%4, i in (0, 3, 4, 9, 10, 12, 15, 24, 33, 41, 43, 51))

# Local metal and repeated register fingers in the irregular central logic.
for x, y, w, h, vert in [
    (266,479,213,20,True),(302,510,39,22,False),(306,538,31,21,False),
    (295,577,46,19,False),(294,601,47,13,False),(367,507,38,28,False),
    (369,537,69,26,False),(368,573,72,18,False),(368,596,71,19,False),
    (365,623,42,22,False),(366,648,38,20,False),(453,577,40,43,False),
    (471,447,39,22,False),(656,68,42,221,False),(616,60,24,219,False),
    (845,357,80,47,True),(57,-9,57,52,True),(349,27,136,39,True),
    (467,702,128,29,True),(467,735,163,30,True),(468,774,162,23,True),
    (-4,672,103,48,True)]:
    island(x,y,w,h,rng.randrange(4),vert)

# Long rows of identical narrow devices are visible at the top and bottom edges.
for x,y,w,h in [(59,-9,55,32),(270,-11,223,32),(341,28,145,39),
                (-3,672,103,47),(465,701,130,29),(467,735,164,33),
                (466,772,163,32),(846,365,78,37),(268,479,196,21)]:
    svg.append(f'<g transform="translate({x} {y}) scale(1 {n(h/32)})">')
    rect(0,0,w,32,'url(#fingers)')
    svg.append('</g>')

for x,y,w,h,style in [(656,65,42,228,'sense'),(619,60,22,220,'sense'),
                       (669,405,256,154,'pins'),(534,283,41,30,'pins'),
                       (469,684,126,14,'pins'),(787,358,58,45,'pins'),
                       (574,36,131,10,'sense')]:
    svg.append(f'<g transform="translate({x} {y})">')
    rect(0,0,w,h,f'url(#{style})')
    svg.append('</g>')

# Short local metal buses sit above the central standard-cell fabric.
for points in [
    [(265,474),(265,558),(269,562),(269,673)],
    [(276,477),(276,642),(286,642),(286,672)],
    [(282,479),(282,513),(297,513),(297,563),(339,563)],
    [(299,500),(439,500),(442,503),(442,568),(359,568),(359,672)],
    [(345,502),(345,559),(353,559),(353,616),(343,616),(343,672)],
    [(292,574),(343,574),(343,598),(292,598)],
    [(362,505),(362,564),(440,564)], [(362,619),(462,619),(462,605)],
    [(446,573),(516,573),(516,632),(492,632)], [(451,504),(451,571),(512,571)],
    [(233,555),(267,555),(267,576),(205,576)], [(320,451),(320,473),(468,473)]]:
    bus(points,2,1.02)
for x,y,w,h in [(370,512,32,9),(370,540,30,8),(370,564,51,6),
                (370,578,32,7),(369,602,36,11),(369,625,28,8),
                (311,544,14,6),(306,600,21,7),(393,456,26,7)]:
    lilac(x,y,w,h,'mesh')

# Peripheral metal corridors and the channels surrounding the main SRAM.
bus([(46,-10),(46,65),(340,65)], 7, 2.5)
bus([(56,-9),(56,49),(59,52),(316,52)], 3, 2)
bus([(33,-5),(33,145),(-10,145)], 4, 2.6)
bus([(31,151),(31,300),(-8,300)], 3, 2.45)
bus([(39,70),(39,420),(-9,420)], 2, 2.15)
bus([(149,70),(149,294),(145,298),(47,298),(47,140)], 2, 2.25)
bus([(154,306),(45,306),(45,334),(103,334),(105,336),(105,379)], 2, 2.3)
bus([(155,72),(155,380),(487,380),(487,285)], 3, 2.3)
bus([(114,-10),(114,43),(314,43)], 2, 2.1)
bus([(257,-7),(257,37),(306,37)], 2, 2)
bus([(268,24),(490,24)], 2, 1.75)

# Left and upper memory arrays. Coordinates refer to the active silicon inside the rim.
copper(164,76,321,291,'word',(50,98,154,206), (6,26,161,284), 4)
copper(-19,92,40,48,'dense',(),(),2)
copper(-23,157,45,133,'dense',(30,69),(),3)
copper(-25,309,47,104,'dense',(35,74),(),3)
copper(41,340,58,38,'dense',(),(34,),2)
copper(547,-38,176,60,'dense',(),(74,123),4)
copper(816,34,125,226,'row',(24,49,78,106,132,161),(),4)
copper(548,153,21,125,'dense',(53,),(),2)
copper(574,37,32,19,'dense',(),(23,),1.6)
copper(732,189,56,69,'dense',(32,),(),3)
copper(766,295,11,48,'word',(),(),1)
copper(790,331,66,11,'dense',(),(),1)
copper(878,305,61,32,'dense',(),(9,),2)
copper(898,-7,42,25,'word',(),(),2)

for args in [
    (7,-10,12,32,'ladder'),(123,13,42,27,'silk',(),(25,)),
    (184,-15,67,50,'mesh'),(53,76,93,55,'silk',(26,),(33,61)),
    (52,152,35,117,'ladder'),(97,308,48,21,'mesh',(),(25,)),
    (123,332,22,43,'silk'),(74,386,32,27,'mesh'),(182,389,50,14,'mesh'),
    (572,62,35,218,'ladder',(),(17,)),(729,115,31,36,'ladder'),
    (762,104,27,47,'ladder'),(755,271,176,17,'mesh'),(782,295,81,34,'mesh'),
    (833,-9,31,24,'mesh')]:
    lilac(*args)
for y,h in [(142,18),(164,18),(187,19),(211,18),(234,16),(254,19),(277,17)]:
    lilac(111,y,21,h,'silk',(),(12,))

rect(163,372,315,5.7,'#c3a4c5')
rect(163,373.1,315,2.4,'#d8bbdf')
strap([(157,74),(157,374),(160,377),(478,377)], 3.1)
strap([(796,139),(796,266),(800,270),(924,270)],2.25)
strap([(491,73),(491,281)],4.3,'#c5a8cc')

# Two combs fan into the westbound trunk. The rails on either side of each
# junction split toward different blocks, as in the reference floorplan.
bus([(499,-12),(499,313),(496,316),(496,384),(493,387),(150,387),(146,383),(146,367)], 3, 2.45)
bus([(511,-12),(511,313),(507,317),(507,390),(503,394),(266,394),(266,426)], 4, 2.6)
bus([(523,-14),(523,315),(519,319),(519,396),(511,404),(312,404),(301,415),
     (301,434),(284,451),(-15,451)], 6, 2.65)
bus([(533,329),(533,404),(517,420),(380,420),(380,453)], 3, 2.5)
bus([(536,377),(536,402),(521,417),(316,417),(314,419),(314,438),(291,461),(205,461),
     (205,534),(197,534),(197,680),(188,689),(162,689),(162,801)], 3, 2.55)
bus([(-12,434),(275,434),(281,428),(281,411)], 3, 2.8, True)

strap([(-15,433.5),(270,433.5),(276.5,427),(276.5,420)], 8.1)
rect(0,429.5,266,8.0,'#d6bbe6')
rect(0,429.9,266,1.3,'#e1c8ee')
rect(0,435.7,266,1.3,'#c6aad9')
strap([(501.6,-10),(501.6,311),(498.7,313.9),(498.7,383),(495.7,386),
       (153,386)], 4.6)
strap([(438,422),(518,422),(532,408),(532,376)], 3.45)
strap([(62,-7),(62,43.5),(67,48.5),(309,48.5)],2.2)

# West vertical channels step sideways as they pass the narrow lilac banks.
bus([(-10,448),(178,448),(178,666),(173,671),(149,671),(141,679),(141,800)], 5, 2.65)
bus([(282,455),(189,455),(189,675),(183,681),(155,681),(151,685),(151,800)], 3, 2.55)
bus([(121,461),(163,461),(163,636),(159,640),(121,640)], 3, 2.4)
bus([(121,466),(153,466),(153,625),(123,625)], 3, 2.2)
bus([(-12,661),(104,661),(104,725),(50,725),(50,797)], 3, 2.3)
bus([(86,457),(86,651),(-8,651)], 3, 2.1)

strap([(150,503),(150,627),(146,631),(124,631)],3.7)
strap([(135,799),(135,679),(144,670),(165,670)],4.2)

# East-west redistribution buses, wrapping around the big lilac memory macro.
bus([(792,16),(792,158),(709,158),(709,293)], 3, 2.3)
bus([(801,129),(801,268),(935,268)], 3, 2.2)
bus([(646,64),(646,310),(739,310),(739,293),(928,293)], 3, 2.45)
bus([(654,62),(654,300),(734,300)], 3, 2.15)
bus([(747,293),(747,322),(548,322),(535,335),(535,639),(532,642),(428,642),
     (417,653),(417,800)], 4, 2.6)
bus([(757,295),(757,332),(551,332),(544,339),(544,646),(538,652),
     (432,652),(426,658),(426,800)], 4, 2.5)
bus([(777,297),(777,343),(554,343),(551,346),(551,651),(542,660),
     (438,660),(434,664),(434,800)], 3, 2.55)
bus([(932,352),(566,352),(566,652),(555,663),(443,663),(439,667),(439,800)], 3, 2.65)
bus([(932,357),(641,357),(641,545),(571,545),(571,657),(562,666),(447,666),
     (443,670),(443,802)], 2, 2.4)
bus([(784,363),(655,363),(655,546)], 3, 2.4)
bus([(782,372),(668,372),(668,402),(928,402)], 3, 2.2)
bus([(571,558),(622,558),(622,674),(454,674),(454,714),(464,714)], 2, 2.55)
bus([(931,569),(619,569),(619,562),(582,562),(582,677),(449,677),(449,800)], 3, 2.6)
bus([(931,579),(737,579),(733,583),(733,690),(713,690)], 4, 2.7)
bus([(922,597),(747,597),(747,698),(926,698)], 2, 2.5)
bus([(922,740),(677,740),(677,803)], 3, 2.4)
bus([(411,797),(411,682),(270,682),(270,678)], 3, 2.5)
bus([(414,675),(344,675),(344,647)], 2, 2)

strap([(567,402),(567,355),(572,350),(781,350)],2.3)
strap([(756,294),(756,330),(551,330),(542,339),(542,449)],3.6)
strap([(562,452),(562,646),(550,658),(451,658)],3.4)
strap([(448,801),(448,674),(452,670),(553,670),(562,661)],3.1)
strap([(735,683),(735,584),(742,577),(930,577)],3.7)
strap([(567,658),(573,652),(573,554),(577,550),(610,550)],2.75)
strap([(655,546),(655,404)],7.8,'#c4a4cd')
strap([(567,507),(567,370)],4.2,'#bd9cbf')

copper(-15,514,90,121,'dense',(30,60,91),(),3)
copper(579,368,54,169,'dense',(34,67,99,133),(),3.5)
copper(688,379,52,19,'dense',(),(),1.8)
copper(597,600,23,69,'dense',(),(),2.2)
copper(753,607,179,88,'word',(41,),(),3.5)
copper(496,587,17,32,'dense',(),(),1.3)
copper(183,702,109,57,'dense',(),(55,),3)
copper(304,702,88,57,'dense',(),(45,),3.2)
copper(183,777,209,27,'word',(),(),3)
copper(715,749,217,49,'row',(),(),4)
copper(714,706,51,24,'dense',(),(22,),2)
copper(846,707,25,22,'dense',(),(),2)
copper(664,689,36,17,'dense',(),(22,),1.5)

for args in [
    (675,419,265,129,'mesh'),(114,501,31,110,'ladder'),(234,479,24,68,'mesh'),
    (209,580,24,66,'ladder'),(241,581,16,65,'ladder'),(293,624,47,34,'mesh'),
    (467,507,25,45,'ladder'),(495,484,30,68,'ladder'),(332,420,40,19,'mesh'),
    (628,574,87,104,'silk',(53,78),(44,)),(607,684,18,33,'mesh'),
    (652,720,18,78,'silk',(),(9,)),(879,706,51,24,'ladder'),
    (833,706,9,23,'silk'),(53,730,71,67,'ladder',(),(35,))]:
    lilac(*args)

# Small changes of layer show as staggered shoulders, stitches and landing pads.
for x,y,w,h in [(153,74,2,28),(162,71,46,1.3),(162,373,44,2.5),
                (219,373,51,2),(329,373,48,2.4),(426,373,42,2.8),
                (547,23,73,2.8),(626,23,42,2),(674,23,47,2.9),
                (45,433,70,1.25),(167,436,48,1),(500,-2,1.8,154),
                (548,383,1.25,93),(558,449,1.8,97),(406,693,2.5,99),
                (754,698,65,2.6),(836,698,64,1.7),(182,761,55,2),
                (242,761,45,1.5),(306,762,42,1.85),(354,761,37,2),
                (580,399,52,1),(580,465,52,1.7),(580,501,52,1.55)]:
    rect(x,y,w,h,'#d8b9dd')
# Short exposed sections of top metal, contact cuts and taps along the channels.
for x,y,length,vertical in [(498,2,307,True),(526,65,240,True),(548,345,98,True),
        (546,457,177,True),(413,660,133,True),(141,691,106,True),
        (189,467,206,True),(165,378,314,False),(269,394,230,False),
        (320,401,187,False),(331,411,177,False),(444,654,90,False),
        (555,324,185,False),(632,573,287,False),(781,291,135,False),
        (57,52,254,False),(60,61,266,False),(4,441,167,False)]:
    for t in range(6,length,11):
        a, b = (x,y+t) if vertical else (x+t,y)
        extent = rng.uniform(.8,4.5)
        color = rng.choice(['#9e7889','#f4dce4','#e8babe','#bdb0cc'])
        rect(a,b,.65 if vertical else extent,extent if vertical else .65,color)
svg.append('<g opacity=".095">')
rect(0,0,920,786,'url(#grain)')
svg.append('</g>')
svg.append('</svg>')
out = '\n'.join(svg) + '\n'
assert len(out.encode()) < 400_000
Path(__file__).resolve().parents[1].joinpath('landing/die.svg').write_text(out)
