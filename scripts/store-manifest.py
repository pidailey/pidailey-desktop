#!/usr/bin/env python3
import os, re, argparse
from pathlib import Path
from xml.etree import ElementTree as ET

BASE='http://schemas.microsoft.com/appx/manifest/foundation/windows10'
UAP='http://schemas.microsoft.com/appx/manifest/uap/windows10'
RESCAP='http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities'

def identity(env):
    name,publisher,display,family=(env.get(k,'') for k in ('MS_STORE_PACKAGE_NAME','MS_STORE_PUBLISHER','MS_STORE_DISPLAY_NAME','MS_STORE_PACKAGE_FAMILY'))
    if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9.-]{1,48}[A-Za-z0-9-]',name):
        raise ValueError('Exact Partner Center Identity/Name required')
    if not publisher.startswith('CN=') or len(publisher)>8192 or any(ord(c)<32 for c in publisher):
        raise ValueError('Exact Partner Center Identity/Publisher required')
    if not display or len(display)>256 or any(ord(c)<32 for c in display):
        raise ValueError('Exact Partner Center PublisherDisplayName required')
    if not re.fullmatch(re.escape(name)+r'_[0-9a-z]{13}',family):
        raise ValueError('Exact matching Package Family Name required')
    return name,publisher,display,family

def version(s):
    if not re.fullmatch(r'[1-9]\d{0,4}\.\d{1,5}\.\d{1,5}\.0',s) or any(int(n)>65535 or str(int(n))!=n for n in s.split('.')):
        raise ValueError('Explicit canonical Store version required: four parts, major >0, final 0, all <=65535')
    return s

def manifest(values,v):
    name,publisher,display,_=values
    for prefix,uri in [('',BASE),('uap',UAP),('rescap',RESCAP)]: ET.register_namespace(prefix,uri)
    def e(parent,key,attrs=None,val=None,ns=BASE):
        child=ET.SubElement(parent,f'{{{ns}}}{key}',attrs or {})
        if val is not None: child.text=val
        return child
    p=ET.Element(f'{{{BASE}}}Package',{'IgnorableNamespaces':'uap rescap'})
    e(p,'Identity',{'Name':name,'Publisher':publisher,'Version':v,'ProcessorArchitecture':'x64'})
    props=e(p,'Properties')
    e(props,'DisplayName',val='Pidailey')
    e(props,'PublisherDisplayName',val=display)
    e(props,'Logo',val=r'Assets\StoreLogo.png')
    d=e(p,'Dependencies')
    e(d,'TargetDeviceFamily',{'Name':'Windows.Desktop','MinVersion':'10.0.22000.0','MaxVersionTested':'10.0.22000.0'})
    e(e(p,'Resources'),'Resource',{'Language':'en-us'})
    app=e(e(p,'Applications'),'Application',{'Id':'Pidailey','Executable':'Pidailey.exe','EntryPoint':'Windows.FullTrustApplication'})
    e(app,'VisualElements',{'DisplayName':'Pidailey','Description':'A native desktop window for Pidailey Workflow and Console','BackgroundColor':'transparent','Square44x44Logo':r'Assets\Square44x44Logo.png','Square150x150Logo':r'Assets\Square150x150Logo.png'},ns=UAP)
    e(e(p,'Capabilities'),'Capability',{'Name':'runFullTrust'},ns=RESCAP)
    ET.indent(p)
    return ET.tostring(p,encoding='utf-8',xml_declaration=True)

def equivalent_manifest(actual_path, values, v):
    def structure(element):
        return (element.tag, tuple(sorted(element.attrib.items())),
                (element.text or '').strip(), tuple(structure(child) for child in element))
    expected=ET.fromstring(manifest(values,v))
    actual=ET.parse(actual_path).getroot()
    return structure(actual)==structure(expected)

def main():
    a=argparse.ArgumentParser()
    a.add_argument('--output',type=Path)
    a.add_argument('--validate-only',action='store_true')
    a.add_argument('--verify',type=Path)
    args=a.parse_args()
    v=version(os.environ.get('MS_STORE_VERSION',''))
    vals=identity(os.environ)
    if args.validate_only:
        print('Fields structurally valid; verify exact Partner Center identity')
    elif args.output:
        args.output.write_bytes(manifest(vals,v))
    elif args.verify:
        if not equivalent_manifest(args.verify,vals,v):
            raise ValueError('Packaged manifest differs semantically from requested identity')
        print('Packaged manifest identity and capabilities match')
    else: a.error('--output, --verify or --validate-only required')

if __name__=='__main__': main()
