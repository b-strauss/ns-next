package io.github.bstrauss.newspeak.debugger

import com.google.gson.JsonObject
import com.intellij.openapi.editor.Document
import com.intellij.openapi.project.Project
import com.intellij.xdebugger.XExpression
import com.intellij.xdebugger.XSourcePosition
import com.intellij.xdebugger.evaluation.ExpressionInfo
import com.intellij.xdebugger.evaluation.XDebuggerEvaluator
import io.github.bstrauss.newspeak.debugger.dap.DapClient
import io.github.bstrauss.newspeak.debugger.dap.DapVariable
import org.jetbrains.concurrency.Promise

/**
 * Evaluates an expression in [frame] through the agent's `evaluate`, as a
 * block in the stop's scope (`debugger.md`, decision 8): the Evaluate
 * dialog, every watch at every stop, and the editor's hover. The answer is
 * a value as the variables view shows one, with its children; an
 * evaluation the agent refuses or that ends with an exception is the
 * error the platform shows in the value's place.
 */
class NewspeakEvaluator(private val client: DapClient, private val frame: NewspeakStackFrame) : XDebuggerEvaluator() {
    /**
     * The editor's value hint -- a hover, or a quick evaluation of the
     * name under the caret -- which the platform asks with the text alone:
     * asked with the context `hover`, which the agent evaluates checked,
     * refused where it would change the program, since the editor
     * evaluates it unasked (`debugger.md`, "Evaluation").
     */
    override fun evaluate(expression: String, callback: XEvaluationCallback, expressionPosition: XSourcePosition?) {
        request(expression, hover = true, callback)
    }

    /**
     * The Evaluate dialog, the watches and the inline watches, which the
     * platform asks with an [XExpression]: asked without a context, which
     * the agent evaluates as the console's, free to change the program.
     */
    override fun evaluate(expression: XExpression, callback: XEvaluationCallback, expressionPosition: XSourcePosition?) {
        request(expression.expression, hover = false, callback)
    }

    private fun request(expression: String, hover: Boolean, callback: XEvaluationCallback) {
        val arguments = JsonObject().apply {
            addProperty("expression", expression)
            addProperty("frameId", frame.id)
            if (hover) addProperty("context", "hover")
        }
        client.request("evaluate", arguments).whenComplete { body, failure ->
            if (failure != null) {
                callback.errorOccurred(messageOf(failure))
            } else {
                callback.evaluated(NewspeakValue(client, DapVariable.evaluated(expression, body)))
            }
        }
    }

    /**
     * The expression at [offset], as the language server answers it from
     * its parse ([HoverExpressions]): a selector's send with its receiver,
     * a name read; none where nothing is evaluated, or where this frame
     * reads the expression's names as other variables. Whether side effects
     * are allowed changes nothing: a hover's evaluation is checked, so one
     * that would change the program is refused and changes nothing.
     */
    override fun getExpressionInfoAtOffsetAsync(
        project: Project,
        document: Document,
        offset: Int,
        sideEffectsAllowed: Boolean,
    ): Promise<ExpressionInfo?> = HoverExpressions.getInstance(project).at(document, offset, frame.sourcePosition, frame.column)
}
