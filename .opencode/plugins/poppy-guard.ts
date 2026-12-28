import { Plugin } from "@opencode/plugin"

const FORBIDDEN_CORPORA = /(calima-msa-s31|LDC[ _-]?SAMA|CLE[ _-]?Urdu)/i

export default Plugin.define({
  id: "poppy.guard",
  async setup(ctx) {
    await ctx.tool.hook("execute.before", (event) => {
      if (event.tool !== "edit" && event.tool !== "write") return

      const input = event.input as {
        filePath?: string
        content?: string
        newString?: string
      }
      const filePath = input.filePath ?? ""
      const payload = input.content ?? input.newString ?? ""

      if (filePath.includes("data_pipeline/") && FORBIDDEN_CORPORA.test(payload)) {
        throw new Error(
          "Blocked by poppy.guard: restricted/non-commercial corpus reference detected in data_pipeline/."
        )
      }
    })
  },
})

