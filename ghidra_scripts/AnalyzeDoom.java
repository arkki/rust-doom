// Map stripped DOOM functions to module error strings and call-graph degrees.
// @category Analysis
import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.*;
import ghidra.program.model.symbol.*;
import ghidra.program.model.address.*;
import java.io.*;
import java.util.*;
import java.util.regex.*;

public class AnalyzeDoom extends GhidraScript {
    static final Pattern MOD = Pattern.compile("\\b(I|V|R|P|G|HU|ST|M|S|W|D|F|A|AM|DEH|WI|T|Z|NS|SDL)_[A-Za-z0-9_]+");

    @Override
    protected void run() throws Exception {
        Program prog = currentProgram;
        FunctionManager fm = prog.getFunctionManager();
        ReferenceManager rm = prog.getReferenceManager();
        Listing listing = prog.getListing();

        // Function -> referenced strings map
        Map<Function, Set<String>> funcStrings = new HashMap<>();
        for (Data d : listing.getDefinedData(true)) {
            if (!d.hasStringValue()) continue;
            Object v = d.getValue();
            String s = (v instanceof String) ? (String) v : d.getDefaultValueRepresentation();
            if (s == null || s.length() < 3) continue;
            s = s.replaceAll("[\\r\\n\\t]+", " ").trim();
            Address a = d.getMinAddress();
            for (Reference r : rm.getReferencesTo(a)) {
                Function f = fm.getFunctionContaining(r.getFromAddress());
                if (f != null) funcStrings.computeIfAbsent(f, k -> new LinkedHashSet<>()).add(s);
            }
        }

        // Call graph: iterate all references, build edges caller->callee
        Map<Function, Set<Function>> callers = new HashMap<>();
        Map<Function, Set<Function>> callees = new HashMap<>();
        ReferenceIterator refs = rm.getReferenceIterator(prog.getMinAddress());
        while (refs.hasNext()) {
            Reference r = refs.next();
            if (!r.getReferenceType().isCall()) continue;
            Function from = fm.getFunctionContaining(r.getFromAddress());
            if (from == null) continue;
            Function to = fm.getFunctionAt(r.getToAddress());
            if (to == null) to = fm.getFunctionContaining(r.getToAddress());
            if (to == null || to == from) continue;
            callees.computeIfAbsent(from, k -> new HashSet<>()).add(to);
            callers.computeIfAbsent(to, k -> new HashSet<>()).add(from);
        }

        FileWriter csv = new FileWriter("/tmp/doom_functions.csv");
        csv.write("entry,name,size,callers,callees,tags,strings\n");
        List<Function> ordered = new ArrayList<>();
        for (Function f : fm.getFunctions(true)) ordered.add(f);
        ordered.sort(Comparator.comparing(Function::getEntryPoint, (a,b)->a.compareTo(b)));
        print("TOTAL_FUNCTIONS=" + ordered.size());
        for (Function f : ordered) {
            AddressSetView body = f.getBody();
            long size = body != null ? body.getNumAddresses() : 0;
            int cIn = callers.getOrDefault(f, Collections.emptySet()).size();
            int cOut = callees.getOrDefault(f, Collections.emptySet()).size();
            Set<String> strs = funcStrings.getOrDefault(f, Collections.emptySet());
            TreeSet<String> tags = new TreeSet<>();
            List<String> interesting = new ArrayList<>();
            for (String s : strs) {
                Matcher m = MOD.matcher(s);
                while (m.find()) tags.add(m.group());
                if (s.length() >= 6 && s.length() <= 110 && !s.matches("^[^A-Za-z]+$")) interesting.add(s);
            }
            if (interesting.size() > 14) interesting = interesting.subList(0, 14);
            csv.write(q(f.getEntryPoint().toString()) + "," + q(f.getName()) + "," + size + "," + cIn + "," + cOut + "," + q(String.join(";", tags)) + "," + q(String.join("|", interesting)) + "\n");
            if (!strs.isEmpty()) {
                print("FUNC " + f.getEntryPoint() + " " + f.getName() + " size=" + size + " in=" + cIn + " out=" + cOut + " tags=" + tags + " strs=" + interesting);
            }
        }
        csv.close();

        FileWriter edges = new FileWriter("/tmp/doom_edges.csv");
        edges.write("src_addr,src_name,dst_addr,dst_name\n");
        for (Function from : ordered) {
            for (Function to : callees.getOrDefault(from, Collections.emptySet())) {
                edges.write(q(from.getEntryPoint().toString()) + "," + q(from.getName()) + "," + q(to.getEntryPoint().toString()) + "," + q(to.getName()) + "\n");
            }
        }
        edges.close();

        // Named thunk / external symbols
        print("=== NAMED_IMPORTS ===");
        for (Function f : fm.getFunctions(true)) {
            String n = f.getName();
            if (n.startsWith("FUN_") || n.startsWith("thunk_")) continue;
            int cIn = callers.getOrDefault(f, Collections.emptySet()).size();
            int cOut = callees.getOrDefault(f, Collections.emptySet()).size();
            print("NAMED " + f.getEntryPoint() + " " + n + " in=" + cIn + " out=" + cOut);
        }
    }
    static String q(String s) {
        if (s == null) return "\"\"";
        return "\"" + s.replace("\"", "\"\"").replace("\n", " ").replace("\r", " ") + "\"";
    }
}
