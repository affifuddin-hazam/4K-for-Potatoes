# A potato, seen from the front, see-through background. blender -b -P potato.py -- out.png size samples
import bpy,sys,math
from mathutils import Vector,noise
import random
out,size,samples=sys.argv[sys.argv.index('--')+1:][:3]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=7,radius=1); o=bpy.context.object
random.seed(11)
eyes=[Vector(v).normalized() for v in [(-.35,-1,.38),(.42,-1,.05),(-.1,-1,-.42),(.75,-.8,.42),(-.8,-.75,-.1),(.35,-.9,.62),(.72,-.75,-.38),(-.55,-.85,-.5)]]
for v in o.data.vertices:
    n=v.co.normalized(); p=n.copy()
    r=1+.13*noise.noise(n*1.1+Vector((3,1,7)))+.05*noise.noise(n*2.3+Vector((9,2,1)))+.012*noise.noise(n*7)
    for i,e in enumerate(eyes):
        d=n-e; s=.075+.02*(i%3); dx=(d.x**2+d.y**2)**.5/1.7; dz=d.z+.25*d.x*d.x
        q=(dx*dx+dz*dz)/(s*s)
        r-=.05*math.exp(-q*1.6); 
        q2=(dx*dx+(dz-.075)**2*2.4)/(s*s); r+=.028*math.exp(-q2)
    p=n*r; v.co=Vector((p.x*1.36+.10*p.z*p.z,p.y*.95,p.z*(.98+.10*p.x)))
o.data.polygons.foreach_set('use_smooth',[True]*len(o.data.polygons))
o.rotation_euler=(0,math.radians(-14),0)
m=bpy.data.materials.new('skin'); m.use_nodes=True; t=m.node_tree; N=t.nodes; L=t.links; b=N['Principled BSDF']
co=N.new('ShaderNodeTexCoord')
def nz(scale,detail=6,rough=.6):
    x=N.new('ShaderNodeTexNoise'); x.inputs['Scale'].default_value=scale; x.inputs['Detail'].default_value=detail; x.inputs['Roughness'].default_value=rough; L.new(co.outputs['Object'],x.inputs['Vector']); return x
def ramp(src,stops):
    r=N.new('ShaderNodeValToRGB'); e=r.color_ramp.elements
    while len(e)<len(stops): e.new(.5)
    for x,(p,c) in zip(e,stops): x.position=p; x.color=(*c,1)
    L.new(src,r.inputs['Fac']); return r
def mix(a,bb,f,mode='MIX'):
    x=N.new('ShaderNodeMix'); x.data_type='RGBA'; x.blend_type=mode; A,B=[i for i in x.inputs if i.type=='RGBA']; F=x.inputs[0]
    L.new(a,A); L.new(bb,B)
    if isinstance(f,float): F.default_value=f
    else: L.new(f,F)
    return [q for q in x.outputs if q.type=='RGBA'][0]
base=ramp(nz(2.2,8).outputs['Fac'],[(.3,(.42,.225,.075)),(.5,(.62,.375,.15)),(.72,(.76,.52,.25))])
spots=ramp(nz(26,3,.5).outputs['Fac'],[(.60,(0,0,0)),(.67,(1,1,1))])
dark=N.new('ShaderNodeRGB'); dark.outputs[0].default_value=(.17,.08,.028,1)
half=N.new('ShaderNodeMath'); half.operation='MULTIPLY'; half.inputs[1].default_value=.75; L.new(spots.outputs[0],half.inputs[0])
c=mix(base.outputs[0],dark.outputs[0],half.outputs[0])
geo=N.new('ShaderNodeNewGeometry'); pit=ramp(geo.outputs['Pointiness'],[(.40,(1,1,1)),(.485,(0,0,0))])
pf=N.new('ShaderNodeMath'); pf.operation='MULTIPLY'; pf.inputs[1].default_value=.8; L.new(pit.outputs[0],pf.inputs[0])
c=mix(c,dark.outputs[0],pf.outputs[0])
L.new(c,b.inputs['Base Color']); b.inputs['Roughness'].default_value=.62
if 'Subsurface Weight' in b.inputs: b.inputs['Subsurface Weight'].default_value=.08; b.inputs['Subsurface Radius'].default_value=(.2,.1,.04)
bump=N.new('ShaderNodeBump'); bump.inputs['Strength'].default_value=.35; bump.inputs['Distance'].default_value=.02; L.new(nz(38,8,.65).outputs['Fac'],bump.inputs['Height']); L.new(bump.outputs[0],b.inputs['Normal'])
o.data.materials.append(m)
def area(loc,power,size_,col):
    l=bpy.data.lights.new('l','AREA'); l.energy=power; l.size=size_; l.color=col; x=bpy.data.objects.new('l',l); x.location=loc; x.rotation_euler=(-Vector(loc)).to_track_quat('-Z','Y').to_euler(); bpy.context.collection.objects.link(x)
area((-3,-4,4.5),520,2.5,(1,.95,.86)); area((4.5,-2.5,.5),120,3,(1,.55,.75)); area((2.5,3.5,3),500,2,(1,.75,.5)); area((-4,2,-2),160,3,(.55,.6,1))
w=bpy.data.worlds.new('w'); bpy.context.scene.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[1].default_value=.25
cam=bpy.data.cameras.new('c'); cam.type='ORTHO'; cam.ortho_scale=3.2; k=bpy.data.objects.new('c',cam); k.location=(0,-8,0); k.rotation_euler=(math.pi/2,0,0); bpy.context.collection.objects.link(k)
s=bpy.context.scene; s.camera=k; s.render.engine='CYCLES'; s.cycles.samples=int(samples); s.cycles.use_denoising=True; s.render.film_transparent=True
s.render.resolution_x=s.render.resolution_y=int(size); s.view_settings.view_transform='AgX'; s.view_settings.look='AgX - Medium High Contrast'; s.render.image_settings.color_mode='RGBA'; s.render.filepath=out
p=bpy.context.preferences.addons['cycles'].preferences
try:
    p.compute_device_type='OPTIX'; p.get_devices(); [setattr(d,'use',d.type=='OPTIX') for d in p.devices]; s.cycles.device='GPU'
except Exception as e: print('CPU',e)
bpy.ops.render.render(write_still=True)
