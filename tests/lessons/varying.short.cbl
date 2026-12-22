      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. TIMES-TABLE.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 BASE-NUMBER    PIC 99   VALUE 7.
       01 STEP-NO        PIC 99.
       01 PRODUCT        PIC 999.
       01 STEP-OUT       PIC Z9.
       01 PRODUCT-OUT    PIC ZZ9.
       PROCEDURE DIVISION.
           PERFORM VARYING STEP-NO FROM 1 BY 1
                   UNTIL STEP-NO = 12
               COMPUTE PRODUCT = BASE-NUMBER * STEP-NO
               MOVE STEP-NO TO STEP-OUT
               MOVE PRODUCT TO PRODUCT-OUT
               DISPLAY STEP-OUT " X " BASE-NUMBER " = " PRODUCT-OUT
           END-PERFORM
           STOP RUN.
