"""Headless Blender static GLB cooker. Run with -- manifest.json destination.
Profile: opaque triangle primitives sharing a baked color/normal atlas, Y up.
Each record = id, file, optional excluded nodes and optional spinning node.
"""
import bpy,json,sys,struct,hashlib
import numpy as np
from pathlib import Path
from mathutils.bvhtree import BVHTree
from mathutils import Matrix,Quaternion

def bc1(img):
    h=len(img)
    if h<4: img=np.tile(img,(4//h,4//h,1));h=4
    a=img.reshape(h//4,4,h//4,4,3).transpose(0,2,1,3,4).reshape(-1,16,3).astype(np.int32)
    # Select endpoints along the dominant colour axis of each block.
    axis=np.ptp(a,axis=1).argmax(1)
    t=a[np.arange(len(a)),:,axis]
    def pack(i):
        c=a[np.arange(len(a)),i]
        return ((c[:,0]>>3)<<11)|((c[:,1]>>2)<<5)|(c[:,2]>>3)
    x,y=pack(t.argmax(1)),pack(t.argmin(1))
    u,v=np.maximum(x,y),np.minimum(x,y)
    def rgb(x):return np.stack([(x>>11)*255//31,((x>>5)&63)*255//63,(x&31)*255//31],axis=1)
    p,q=rgb(u),rgb(v)
    best=np.full(t.shape,1000000);bits=np.zeros(t.shape,dtype=np.uint32)
    for i,c in enumerate([p,q,(p*2+q)//3,(p+2*q)//3]):
        d=np.sum((a-c[:,None])**2,axis=2)
        bits[d<best]=i;best=np.minimum(best,d)
    return np.stack([u|(v<<16),np.sum(bits<<(2*np.arange(16)),axis=1)],1).astype('<u4').tobytes()

def texture(raw,mask,normal):
    # Decode embedded PNG via Blender without a colour-space conversion.
    tmp=Path(bpy.app.tempdir)/'atlas.png'
    tmp.write_bytes(raw)
    im=bpy.data.images.load(str(tmp),check_existing=False)
    im.colorspace_settings.name='Non-Color'
    n=im.size[0]
    assert n==im.size[1] and n in (1024,2048,4096)
    a=np.empty(n*n*4,'f');im.pixels.foreach_get(a)
    a=(a.reshape(n,n,4)[::-1,:,:3]*255+.5).astype('uint8')
    bpy.data.images.remove(im);tmp.unlink()
    for uv in mask:
        for tri in uv:
            x,y=np.floor(tri.min(0)*n).astype(int);X,Y=np.ceil(tri.max(0)*n).astype(int)
            a[max(y-4,0):Y+4,max(x-4,0):X+4]=[128,128,255] if normal else 0
    source=a
    data=bytearray()
    while n:
        if n<=1024:data.extend(bc1(a))
        if n==1:break
        n//=2
        a=((a[::2,::2].astype('uint16')+a[1::2,::2]+a[::2,1::2]+a[1::2,1::2]+2)//4).astype('uint8')
    return data,source

def separate(a,ix,component,size):
    # Only resolve parallel, co-facing layers. Opposite normals usually mean
    # a butt joint, which must stay closed. Translate whole welded pieces.
    xyz=a[:,:3]
    tree=BVHTree.FromPolygons(xyz.tolist(),ix.tolist(),all_triangles=True)
    tri=xyz[ix]
    normals=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
    area=np.linalg.norm(normals,axis=1)
    normals/=np.maximum(area[:,None],1e-12)
    ids=component[ix[:,0]]
    shifts={}
    planes={}
    for i,center in enumerate(tri.mean(1).tolist()):
        if area[i]<.0002:continue
        for _,n,j,_ in tree.find_nearest_range(center,.0016):
            if ids[i]==ids[j] or n.dot(normals[i])<.99999:continue
            # Give the smaller trim the exposed surface on a tie.
            k=min((i,j),key=lambda t:(size[t],ids[t]))
            key=ids[k]
            if size[k]>4.:
                # On long structural members extend just the contact plane.
                if area[k]>.02:planes[key]=k
                continue
            if key not in shifts or area[i]>shifts[key][0]:
                shifts[key]=(area[i],normals[k])
    delta=np.zeros_like(xyz)
    for k,(_,n) in shifts.items():delta[k]=n*.004
    shift=delta[component]
    for key,k in planes.items():
        subset=np.flatnonzero(component==key)
        distance=(xyz[subset]-tri[k,0])@normals[k]
        shift[subset[np.abs(distance)<.0001]]=normals[k]*.004
    xyz+=shift

def bake(parts,source):
    # Keep moving submeshes independent of lighting in their rest pose.
    xyz=[];faces=[];offset=0
    for _,_,a,ix,_,spin in parts:
        if spin:continue
        xyz.extend(a[:,:3].tolist());faces.extend((ix.astype(np.int64)+offset).tolist())
        offset+=len(a)
    tree=BVHTree.FromPolygons(xyz,faces,all_triangles=True) if faces else None
    for _,_,a,ix,_,spin in parts:
        # Sample inside UV islands before BC compression or mip filtering.
        uv=a[:,10:12][ix]*len(source)
        mid=uv.mean(1)
        rgb=np.zeros((len(a),3))
        count=np.zeros(len(a))
        for j in range(3):
            col=0.
            for t in (0.,.42,.74):
                x,y=np.clip(mid*(1-t)+uv[:,j]*t,0,len(source)-1).astype(int).T
                col=col+source[y,x].astype(float)
            np.add.at(rgb,ix[:,j],col)
            np.add.at(count,ix[:,j],3)
        rgba=a.view('uint8')[:,60:64]
        rgba[:,:3]=np.rint(rgb/np.maximum(count[:,None],1))
        rgba[:,3]=255
        if spin or tree is None:continue
        # Cosine-weighted short rays over a deterministic Fibonacci sphere.
        p=a[:,:3];normal=a[:,3:6]
        normal=normal/np.maximum(np.linalg.norm(normal,axis=1,keepdims=True),1e-8)
        origins=(p+normal*.012).tolist()
        total=np.zeros(len(a));blocked=np.zeros(len(a))
        for i in range(24):
            y=(i+.5)/12.-1
            r=np.sqrt(1-y*y);angle=i*2.39996323
            direction=(r*np.cos(angle),y,r*np.sin(angle))
            weight=np.maximum(0,(normal*direction).sum(1))
            total+=weight
            for k in np.flatnonzero(weight):
                dist=tree.ray_cast(origins[k],direction,1.25)[3]
                if dist is not None:blocked[k]+=weight[k]*(1-dist/1.25)
        # Byte zero is reserved for legacy assets without baked attributes.
        rgba[:,3]=np.maximum(1,np.rint(255*(1-blocked/np.maximum(total,1e-8))))

def cook(rec,source,dest):
    raw=source.read_bytes()
    magic,version,total,length,typ=struct.unpack_from('<4s4I',raw)
    assert (magic,version,total,typ)==(b'glTF',2,len(raw),0x4e4f534a)
    doc=json.loads(raw[20:20+length]);base=28+length
    assert not doc.get('skins') and len(doc['buffers'])==1 and 'uri' not in doc['buffers'][0]
    def view(i):
        b=doc['bufferViews'][i];s=base+b.get('byteOffset',0)
        return memoryview(raw)[s:s+b['byteLength']]
    def get(i):
        a=doc['accessors'][i];v=a['bufferView']
        k={'VEC3':3,'VEC4':4,'VEC2':2,'SCALAR':1}[a['type']]
        t=np.dtype({5126:'<f4',5125:'<u4',5123:'<u2',5121:'u1'}[a['componentType']])
        return np.ndarray((a['count'],k),t,view(v),a.get('byteOffset',0),(doc['bufferViews'][v].get('byteStride',k*t.itemsize),t.itemsize))
    parts=[];seen=set();mask=[];maps=[set(),set()]
    def visit(i,parent):
        assert i not in seen;seen.add(i)
        n=doc['nodes'][i];name=n.get('name',str(i))
        x,y,z,w=n.get('rotation',[0,0,0,1])
        local=Matrix(np.array(n['matrix']).reshape(4,4).T) if 'matrix' in n else Matrix.LocRotScale(n.get('translation',[0]*3),Quaternion((w,x,y,z)),n.get('scale',[1]*3))
        m=parent@local
        for child in n.get('children',[]):visit(child,m)
        if 'mesh' not in n:return
        for prim in doc['meshes'][n['mesh']]['primitives']:
            assert prim.get('mode',4)==4
            attr=prim['attributes'];uv=get(attr['TEXCOORD_0'])
            ix=get(prim['indices']).reshape(-1,3) if 'indices' in prim else np.arange(len(uv)).reshape(-1,3)
            if name in rec.get('exclude',[]):
                mask.append(uv[ix]);continue
            mat=doc['materials'][prim['material']]
            assert mat.get('alphaMode','OPAQUE')=='OPAQUE'
            pbr=mat['pbrMetallicRoughness']
            for j,ref in enumerate([pbr['baseColorTexture'],mat.get('normalTexture')]):
                if ref:maps[j].add(doc['textures'][ref['index']]['source'])
            a=np.zeros((len(uv),16),'<f4');rot=np.array(m)[:3,:3]
            a[:,:3]=get(attr['POSITION'])@rot.T+np.array(m)[:3,3]
            a[:,3:6]=get(attr['NORMAL'])@np.linalg.inv(rot)
            a[:,6:9]=get(attr['TANGENT'])[:,:3]@rot.T
            a[:,9]=get(attr['TANGENT'])[:,3]*np.sign(np.linalg.det(rot))
            if np.linalg.det(rot)<0:ix=ix[:,::-1]
            a[:,10:12]=uv;a[:,12]=pbr.get('roughnessFactor',1)
            a[:,13]=max(mat.get('emissiveFactor',[0]))
            a[:,14]=1 if 'normalTexture' in mat else 0
            assert np.isfinite(a).all()
            parts.append((name,np.array(m)[:3,3],a,ix))
    for root in doc['scenes'][doc.get('scene',0)]['nodes']:visit(root,Matrix.Identity(4))
    assert all(len(k)==1 for k in maps)
    out=bytearray(b'ARQSTAT1'+struct.pack('<I',len(parts)))
    for normal,k in enumerate(maps):
        data,pixels=texture(view(doc['images'][next(iter(k))]['bufferView']),mask,normal)
        out.extend(data)
        if not normal:color=pixels
    prepared=[]
    for name,pivot,a,ix in parts:
        # Keep whole connected components. UV seams must not split a component.
        _,rev=np.unique(a[:,:3],axis=0,return_inverse=True)
        # Remove identical faces even across UV seams. Preserve winding.
        rev=rev.ravel()
        links=rev[ix]
        order=(links.argmin(1)[:,None]+np.arange(3))%3
        cyclic=np.take_along_axis(links,order,axis=1)
        keep=np.sort(np.unique(cyclic,axis=0,return_index=True)[1])
        ix=ix[keep];links=links[keep]
        root=np.arange(rev.max()+1)
        while True:
            prev=root.copy()
            np.minimum.at(root,links,root[links].min(1)[:,None])
            root=root[root]
            if np.array_equal(prev,root):break
        c=root[rev];lo=np.full((len(root),3),np.inf);hi=-lo
        np.minimum.at(lo,c,a[:,:3]);np.maximum.at(hi,c,a[:,:3])
        scale=np.linalg.norm((hi-lo)[c[ix[:,0]]],axis=1)
        spin=name==rec.get('rotate')
        if not spin:separate(a,ix,c,scale)
        prepared.append((name,pivot,a,ix,scale,spin))
    bake(prepared,color)
    for name,pivot,a,ix,scale,spin in prepared:
        ix=ix[np.argsort(-scale,kind='stable')]
        h=int.from_bytes(hashlib.sha256((rec['id']+'/'+name).encode()).digest()[:8],'little')
        out.extend(struct.pack('<Q5I3f',h,int(spin),len(a),ix.size,int((scale>.33).sum())*3,int((scale>.82).sum())*3,*pivot))
        out.extend(a.tobytes());out.extend(ix.astype('<u4').tobytes())
    dest.write_bytes(out)
    print(rec['id'],len(out),len(parts),flush=True)

if __name__=='__main__':
    manifest,out=map(lambda s:Path(s).resolve(),sys.argv[sys.argv.index('--')+1:])
    out.mkdir(exist_ok=True,parents=True)
    for rec in json.loads(manifest.read_text(encoding='utf-8-sig')):
        assert rec['id'].isalnum()
        cook(rec,manifest.parent/rec['file'],out/(rec['id']+'.arqm'))
