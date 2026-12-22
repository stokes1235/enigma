#!/usr/bin/env python3
"""Read descriptor/command metadata from extracted client LuaJIT modules.

Only modules/proto/* and the declarative module_cmd table are loaded. Descriptor
constructors are inert tables; client game code, IO and native module loading are
not used. Requires lupa with the LuaJIT 2.1 runtime.
"""

import argparse
import json
from pathlib import Path

from lupa.luajit21 import LuaRuntime


def extract(index_path, output):
    index = json.loads(index_path.read_text(encoding="utf-8"))
    lua = LuaRuntime(encoding=None, unpack_returned_tuples=True,
                     register_eval=False, register_builtins=False)
    lua.execute(b'''
        python=nil; io=nil; os=nil; debug=nil; package.loadlib=nil
        package.path=''; package.cpath=''
        local pb={}
        for _,name in ipairs({'Descriptor','FieldDescriptor','EnumDescriptor',
                              'EnumValueDescriptor','FileDescriptor'}) do
            pb[name]=function() return {} end
        end
        pb.Message=function(d) return {_descriptor=d} end
        pb.Enum=function(d) return {_descriptor=d} end
        package.loaded['protobuf.protobuf']=pb
        protobuf=pb
        function add_module(name,data)
            package.preload[name]=assert(loadstring(data))
        end
        function setGlobal(k,v) rawset(_G,k,v) end
    ''')
    modules = {}
    for name, path in index.items():
        if name.startswith("@modules/proto/"):
            module = name[1:-4].replace("/", ".")
            modules[module] = Path(path)
            lua.globals().add_module(module.encode(), Path(path).read_bytes())
    for module in sorted(modules):
        lua.eval(b"require")(module.encode())

    address = lua.eval(b"tostring")
    descriptors = {}
    owners = {}
    for module in sorted(modules):
        table = lua.globals().package.loaded[module.encode()]
        for key, value in table.items():
            if (isinstance(key, bytes) and key.endswith(b"_MSG")
                    and value[b"fields"] is not None):
                name = value[b"name"].decode()
                identifier = module + "." + name
                descriptors[identifier] = value
                owners[address(value)] = identifier

    messages = {}
    for identifier, value in sorted(descriptors.items()):
        fields = []
        for _, field in value[b"fields"].items():
            entry = {key: field[key.encode()] for key in ("number", "type", "label")}
            entry["name"] = field[b"name"].decode()
            if field[b"message_type"] is not None:
                entry["messageType"] = owners[address(field[b"message_type"])]
            if field[b"enum_type"] is not None:
                entry["enumType"] = field[b"enum_type"][b"full_name"].decode()
            fields.append(entry)
        messages[identifier] = {
            "name": value[b"name"].decode(),
            "fields": sorted(fields, key=lambda row: row["number"]),
        }

    lua.execute(Path(index["@modules/setting/module_cmd.lua"]).read_bytes())
    commands = {}
    for number, value in lua.globals().module_cmd.items():
        commands[str(number)] = {"module": value[1].decode(), "request": value[2].decode()}
        if value[3] is not None:
            commands[str(number)]["reply"] = value[3].decode()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps({"messages": messages, "commands": commands},
                                 ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Extracted {len(messages)} messages and {len(commands)} commands to {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("index", type=Path, help="JSON mapping Lua chunk names to local files")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    extract(args.index, args.output)
