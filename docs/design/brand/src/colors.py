import math
def oklch_hex(L,C,H):
    a=C*math.cos(math.radians(H)); b=C*math.sin(math.radians(H))
    l_=L+0.3963377774*a+0.2158037573*b; m_=L-0.1055613458*a-0.0638541728*b; s_=L-0.0894841775*a-1.2914855480*b
    l,m,s=l_**3,m_**3,s_**3
    r=4.0767416621*l-3.3077115913*m+0.2309699292*s; g=-1.2684380046*l+2.6097574011*m-0.3413193965*s; bb=-0.0041960863*l-0.7034186147*m+1.7076147010*s
    def enc(x):
        ing = -1e-4<=x<=1+1e-4; x=min(max(x,0),1)
        return (round(255*(12.92*x if x<=0.0031308 else 1.055*x**(1/2.4)-0.055)), ing)
    out=[enc(v) for v in (r,g,bb)]
    return '#%02x%02x%02x'%tuple(o[0] for o in out), all(o[1] for o in out)
T={'accent-dark':(0.73,0.13,45),'accent-light':(0.55,0.14,42),'sage':(0.72,0.075,145),'sage-light':(0.52,0.08,145),'teal':(0.66,0.06,215),
'walnut':(0.24,0.028,50),'paper':(0.95,0.025,86),'ink':(0.16,0.02,45),'paper-text':(0.94,0.022,85),'pin-light':(0.55,0.15,28),'pin-dark':(0.66,0.13,30),'ember':(0.55,0.13,35),'warn':(0.76,0.12,18),'warn-light':(0.50,0.16,22)}
if __name__=='__main__':
    for k,v in T.items(): print(k, v, *oklch_hex(*v))
